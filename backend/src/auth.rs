use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::{FromRequestParts, Query, State},
    http::{request::Parts, HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand_core::{OsRng, RngCore};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::{
    db::{log_activity, AppState},
    models::{LoginPayload, RegisterPayload, UserPublic},
};

pub fn api_error(status: StatusCode, msg: impl Into<String>) -> (StatusCode, Json<serde_json::Value>) {
    (status, Json(json!({ "error": msg.into() })))
}

pub fn extract_ip(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            headers
                .get("x-real-ip")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("Hash error: {e}"))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .ok()
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: i64,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub exp: usize,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: i64,
    pub email: String,
    pub display_name: String,
    pub role: String,
}

impl AuthUser {
    pub fn is_super_admin(&self) -> bool {
        self.role == "super-admin"
    }

    pub fn is_admin(&self) -> bool {
        self.role == "admin" || self.role == "super-admin"
    }
}

pub fn create_jwt(secret: &str, user: &UserPublic) -> Result<String, String> {
    let exp = (Utc::now() + Duration::days(30)).timestamp() as usize;
    let claims = Claims {
        sub: user.id,
        email: user.email.clone(),
        display_name: user.display_name.clone(),
        role: user.role.clone(),
        exp,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| format!("JWT encode error: {e}"))
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = (StatusCode, Json<serde_json::Value>);

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header_token = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer ").map(str::to_string));

        let token = if let Some(t) = header_token {
            t
        } else {
            Query::<TokenQuery>::from_request_parts(parts, state)
                .await
                .ok()
                .and_then(|q| q.token.clone())
                .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Authentification requise."))?
        };

        let decoded = decode::<Claims>(
            &token,
            &DecodingKey::from_secret(state.jwt_secret.as_bytes()),
            &Validation::default(),
        )
        .map_err(|_| api_error(StatusCode::UNAUTHORIZED, "Session invalide ou expirée."))?;

        // Always read live role & identity from DB so admin role changes take effect immediately
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let user = conn
            .query_row(
                "SELECT id, email, display_name, role FROM users WHERE id = ?1",
                params![decoded.claims.sub],
                |r| {
                    Ok(AuthUser {
                        id: r.get(0)?,
                        email: r.get(1)?,
                        display_name: r.get(2)?,
                        role: r.get(3)?,
                    })
                },
            )
            .map_err(|_| api_error(StatusCode::UNAUTHORIZED, "Utilisateur introuvable."))?;

        Ok(user)
    }
}

fn is_local_auth_enabled(state: &AppState) -> bool {
    state
        .db
        .lock()
        .ok()
        .and_then(|conn| {
            crate::db::get_setting::<crate::models::AuthSettings>(
                &conn,
                crate::gdrive::AUTH_SETTINGS_KEY,
            )
        })
        .map(|a| a.local_auth_enabled)
        .unwrap_or(true)
}

pub async fn register_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<RegisterPayload>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if !is_local_auth_enabled(&state) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "L'authentification locale (sans SSO) est désactivée par le Super-Admin.",
        ));
    }
    if !state.allow_registration {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Les inscriptions publiques sont désactivées.",
        ));
    }

    let email = payload.email.trim().to_lowercase();
    let display_name = payload.display_name.trim().to_string();
    let password = payload.password;

    if email.is_empty() || !email.contains('@') {
        return Err(api_error(StatusCode::BAD_REQUEST, "Adresse e-mail invalide."));
    }
    if display_name.chars().count() < 2 {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Le nom affiché doit contenir au moins 2 caractères.",
        ));
    }
    if password.len() < 6 {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Le mot de passe doit contenir au moins 6 caractères.",
        ));
    }

    let pw_hash = hash_password(&password)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let now = Utc::now().to_rfc3339();
    let ip = extract_ip(&headers);

    let user = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let existing: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM users WHERE email = ?1",
                params![email],
                |r| r.get(0),
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        if existing > 0 {
            return Err(api_error(
                StatusCode::CONFLICT,
                "Un compte existe déjà avec cet e-mail.",
            ));
        }

        let total_users: i64 = conn
            .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let role = if total_users == 0 {
            "super-admin"
        } else {
            "member"
        };

        conn.execute(
            "INSERT INTO users (email, display_name, password_hash, role, last_login_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![email, display_name, pw_hash, role, now],
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let uid = conn.last_insert_rowid();
        log_activity(
            &conn,
            Some(uid),
            &email,
            &display_name,
            "register",
            Some("user"),
            Some(uid),
            Some(&display_name),
            &format!("Nouveau compte créé (rôle: {role})"),
            ip.as_deref(),
        );

        UserPublic {
            id: uid,
            email,
            display_name,
            role: role.to_string(),
            created_at: now,
        }
    };

    let token = create_jwt(&state.jwt_secret, &user)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(json!({ "token": token, "user": user })))
}

pub async fn login_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<LoginPayload>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if !is_local_auth_enabled(&state) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "L'authentification locale (sans SSO) est désactivée par le Super-Admin.",
        ));
    }
    let email = payload.email.trim().to_lowercase();
    let ip = extract_ip(&headers);

    let (user, stored_hash) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        conn.query_row(
            "SELECT id, email, display_name, role, created_at, password_hash
             FROM users WHERE email = ?1",
            params![email],
            |r| {
                Ok((
                    UserPublic {
                        id: r.get(0)?,
                        email: r.get(1)?,
                        display_name: r.get(2)?,
                        role: r.get(3)?,
                        created_at: r.get(4)?,
                    },
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .map_err(|_| api_error(StatusCode::UNAUTHORIZED, "E-mail ou mot de passe incorrect."))?
    };

    if !verify_password(&payload.password, &stored_hash) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "E-mail ou mot de passe incorrect.",
        ));
    }

    {
        if let Ok(conn) = state.db.lock() {
            let now = Utc::now().to_rfc3339();
            let _ = conn.execute(
                "UPDATE users SET last_login_at = ?1 WHERE id = ?2",
                params![now, user.id],
            );
            log_activity(
                &conn,
                Some(user.id),
                &user.email,
                &user.display_name,
                "login",
                Some("user"),
                Some(user.id),
                Some(&user.display_name),
                "Connexion locale",
                ip.as_deref(),
            );
        }
    }

    let token = create_jwt(&state.jwt_secret, &user)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(json!({ "token": token, "user": user })))
}

pub async fn me_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let user = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        conn.query_row(
            "SELECT id, email, display_name, role, created_at FROM users WHERE id = ?1",
            params![auth.id],
            |r| {
                Ok(UserPublic {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    display_name: r.get(2)?,
                    role: r.get(3)?,
                    created_at: r.get(4)?,
                })
            },
        )
        .map_err(|_| api_error(StatusCode::UNAUTHORIZED, "Utilisateur introuvable."))?
    };

    Ok(Json(json!({ "user": user })))
}

// ============================================================================
// OIDC SSO (oussamma.tn + PKCE S256)
// ============================================================================

fn random_b64(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

#[derive(Debug, Deserialize)]
struct OidcDiscoveryDoc {
    authorization_endpoint: Option<String>,
    token_endpoint: Option<String>,
    userinfo_endpoint: Option<String>,
}

async fn resolve_oidc_endpoints(base_url: &str) -> (String, String, String) {
    let base = base_url.trim_end_matches('/');
    let disc_url = format!("{base}/.well-known/openid-configuration");
    if let Ok(cli) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
    {
        if let Ok(resp) = cli.get(&disc_url).send().await {
            if resp.status().is_success() {
                if let Ok(doc) = resp.json::<OidcDiscoveryDoc>().await {
                    if let (Some(auth), Some(tok)) =
                        (doc.authorization_endpoint, doc.token_endpoint)
                    {
                        return (auth, tok, doc.userinfo_endpoint.unwrap_or_default());
                    }
                }
            }
        }
    }
    (
        format!("{base}/oauth/authorize"),
        format!("{base}/oauth/token"),
        format!("{base}/oauth/userinfo"),
    )
}

pub async fn sso_start_handler(State(state): State<AppState>) -> Response {
    if !state.sso_configured() {
        return Redirect::to("/?sso_error=sso_not_configured").into_response();
    }

    let (auth_url, _, _) = resolve_oidc_endpoints(&state.oussamma_base_url).await;
    let oidc_state = random_b64(24);
    let code_verifier = random_b64(32);
    let nonce = random_b64(16);
    let code_challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()));

    {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => return Redirect::to("/?sso_error=db_error").into_response(),
        };
        let _ = conn.execute(
            "INSERT INTO oidc_states (state, code_verifier, nonce, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![oidc_state, code_verifier, nonce, Utc::now().to_rfc3339()],
        );
    }

    let sep = if auth_url.contains('?') { '&' } else { '?' };
    let target = format!(
        "{auth_url}{sep}response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&nonce={}&code_challenge={}&code_challenge_method=S256",
        urlencoding::encode(&state.sso_client_id),
        urlencoding::encode(&state.sso_redirect_uri),
        urlencoding::encode("openid profile email"),
        urlencoding::encode(&oidc_state),
        urlencoding::encode(&nonce),
        urlencoding::encode(&code_challenge),
    );
    Redirect::temporary(&target).into_response()
}

#[derive(Debug, Deserialize)]
pub struct SsoCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OidcTokenResponse {
    access_token: Option<String>,
    id_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OidcUserInfo {
    sub: Option<String>,
    email: Option<String>,
    name: Option<String>,
    preferred_username: Option<String>,
    roles: Option<Vec<String>>,
}

pub async fn sso_callback_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SsoCallbackQuery>,
) -> Response {
    if let Some(err) = q.error {
        return Redirect::to(&format!("/?sso_error={}", urlencoding::encode(&err))).into_response();
    }

    let code = q.code.unwrap_or_default();
    let st = q.state.unwrap_or_default();
    if code.is_empty() || st.is_empty() {
        return Redirect::to("/?sso_error=missing_code_or_state").into_response();
    }

    let code_verifier = {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => return Redirect::to("/?sso_error=db_error").into_response(),
        };
        let row: Option<String> = conn
            .query_row(
                "SELECT code_verifier FROM oidc_states WHERE state = ?1",
                params![st],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        let _ = conn.execute("DELETE FROM oidc_states WHERE state = ?1", params![st]);

        match row {
            Some(v) => v,
            None => return Redirect::to("/?sso_error=invalid_state").into_response(),
        }
    };

    let (_, token_url, userinfo_url) = resolve_oidc_endpoints(&state.oussamma_base_url).await;
    let http = reqwest::Client::new();
    let token_res = http
        .post(&token_url)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &state.sso_redirect_uri),
            ("client_id", &state.sso_client_id),
            ("client_secret", &state.sso_client_secret),
            ("code_verifier", &code_verifier),
        ])
        .send()
        .await;

    let Ok(tok_resp) = token_res else {
        return Redirect::to("/?sso_error=token_exchange_failed").into_response();
    };
    if !tok_resp.status().is_success() {
        tracing::warn!("OIDC token exchange rejected: HTTP {}", tok_resp.status());
        return Redirect::to("/?sso_error=token_rejected").into_response();
    }

    let Ok(tok_json) = tok_resp.json::<OidcTokenResponse>().await else {
        return Redirect::to("/?sso_error=invalid_token_json").into_response();
    };

    let mut user_info: Option<OidcUserInfo> = None;
    if let Some(access_tok) = tok_json.access_token.as_deref() {
        if !userinfo_url.is_empty() {
            if let Ok(ui_resp) = http
                .get(&userinfo_url)
                .bearer_auth(access_tok)
                .send()
                .await
            {
                if ui_resp.status().is_success() {
                    user_info = ui_resp.json::<OidcUserInfo>().await.ok();
                }
            }
        }
    }

    if user_info.is_none() {
        if let Some(id_tok) = tok_json.id_token.as_deref() {
            let parts: Vec<&str> = id_tok.split('.').collect();
            if parts.len() == 3 {
                if let Ok(bytes) = URL_SAFE_NO_PAD.decode(parts[1]) {
                    user_info = serde_json::from_slice::<OidcUserInfo>(&bytes).ok();
                }
            }
        }
    }

    let Some(ui) = user_info else {
        return Redirect::to("/?sso_error=userinfo_failed").into_response();
    };

    let email = ui.email.unwrap_or_default().trim().to_lowercase();
    if email.is_empty() {
        return Redirect::to("/?sso_error=missing_email_claim").into_response();
    }

    let display_name = ui
        .name
        .or(ui.preferred_username)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| email.split('@').next().unwrap_or("Utilisateur").to_string());
    let sso_subject = ui.sub.unwrap_or_else(|| email.clone());
    let oidc_roles = ui.roles.unwrap_or_default();
    let oidc_is_super = oidc_roles.iter().any(|r| r == "super-admin");
    let oidc_is_admin = oidc_roles.iter().any(|r| r == "admin" || r == "administrator");
    let ip = extract_ip(&headers);
    let now = Utc::now().to_rfc3339();

    let user = {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => return Redirect::to("/?sso_error=db_error").into_response(),
        };

        let existing: Option<(i64, String, String)> = conn
            .query_row(
                "SELECT id, role, created_at FROM users WHERE email = ?1",
                params![email],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .unwrap_or(None);

        let usr = if let Some((id, current_role, created_at)) = existing {
            let new_role = if oidc_is_super {
                "super-admin"
            } else if oidc_is_admin && current_role != "super-admin" {
                "admin"
            } else {
                current_role.as_str()
            };
            let _ = conn.execute(
                "UPDATE users SET display_name = ?1, role = ?2, sso_subject = ?3, last_login_at = ?4 WHERE id = ?5",
                params![display_name, new_role, sso_subject, now, id],
            );
            UserPublic {
                id,
                email,
                display_name,
                role: new_role.to_string(),
                created_at,
            }
        } else {
            let total_users: i64 = conn
                .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
                .unwrap_or(0);
            let role = if total_users == 0 || oidc_is_super {
                "super-admin"
            } else if oidc_is_admin {
                "admin"
            } else {
                "member"
            };
            let random_pw = hash_password(&random_b64(24)).unwrap_or_default();
            if conn
                .execute(
                    "INSERT INTO users (email, display_name, password_hash, role, sso_subject, last_login_at, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                    params![email, display_name, random_pw, role, sso_subject, now],
                )
                .is_err()
            {
                return Redirect::to("/?sso_error=user_create_failed").into_response();
            }
            UserPublic {
                id: conn.last_insert_rowid(),
                email,
                display_name,
                role: role.to_string(),
                created_at: now,
            }
        };

        log_activity(
            &conn,
            Some(usr.id),
            &usr.email,
            &usr.display_name,
            "login_sso",
            Some("user"),
            Some(usr.id),
            Some(&usr.display_name),
            &format!("Connexion SSO oussamma.tn (rôle: {})", usr.role),
            ip.as_deref(),
        );
        usr
    };

    match create_jwt(&state.jwt_secret, &user) {
        Ok(token) => Redirect::to(&format!("/?sso_token={}", urlencoding::encode(&token)))
            .into_response(),
        Err(_) => Redirect::to("/?sso_error=jwt_failed").into_response(),
    }
}
