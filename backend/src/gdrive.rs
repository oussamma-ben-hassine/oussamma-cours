use axum::{
    body::Body,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    db::{get_setting, set_setting},
    models::{GoogleDriveConfig, StorageSettings},
};

pub const STORAGE_SETTINGS_KEY: &str = "storage_settings";
pub const AUTH_SETTINGS_KEY: &str = "auth_settings";

pub fn load_storage_settings(conn: &rusqlite::Connection) -> StorageSettings {
    get_setting::<StorageSettings>(conn, STORAGE_SETTINGS_KEY).unwrap_or_default()
}

pub fn save_storage_settings(
    conn: &rusqlite::Connection,
    cfg: &StorageSettings,
) -> Result<(), String> {
    set_setting(conn, STORAGE_SETTINGS_KEY, cfg)
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResp {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleFileResp {
    id: String,
}

#[derive(Debug, Deserialize)]
struct GoogleFileList {
    files: Option<Vec<GoogleFileResp>>,
}

#[derive(Debug, Deserialize)]
struct GoogleAboutResp {
    user: Option<GoogleAboutUser>,
}

#[derive(Debug, Deserialize)]
struct GoogleAboutUser {
    #[serde(rename = "emailAddress")]
    email_address: Option<String>,
}

pub fn gdrive_redirect_uri(public_base_url: &str) -> String {
    format!(
        "{}/api/admin/storage/gdrive/callback",
        public_base_url.trim_end_matches('/')
    )
}

pub async fn exchange_code_for_tokens(
    cfg: &GoogleDriveConfig,
    code: &str,
    redirect_uri: &str,
) -> Result<(String, Option<String>), String> {
    let cli = reqwest::Client::new();
    let resp = cli
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code),
            ("client_id", cfg.client_id.trim()),
            ("client_secret", cfg.client_secret.trim()),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| format!("Google OAuth erreur réseau: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google OAuth refusé ({status}): {body}"));
    }

    let parsed: GoogleTokenResp = resp
        .json()
        .await
        .map_err(|e| format!("Réponse token invalide: {e}"))?;
    Ok((parsed.access_token, parsed.refresh_token))
}

pub async fn get_access_token(cfg: &GoogleDriveConfig) -> Result<String, String> {
    if cfg.client_id.trim().is_empty()
        || cfg.client_secret.trim().is_empty()
        || cfg.refresh_token.trim().is_empty()
    {
        return Err("Google Drive n'est pas encore connecté.".to_string());
    }

    let cli = reqwest::Client::new();
    let resp = cli
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", cfg.client_id.trim()),
            ("client_secret", cfg.client_secret.trim()),
            ("refresh_token", cfg.refresh_token.trim()),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
        .map_err(|e| format!("Rafraîchissement token Google échoué: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Token Google expiré ou révoqué ({status}): {body}"));
    }

    let parsed: GoogleTokenResp = resp
        .json()
        .await
        .map_err(|e| format!("Réponse refresh token invalide: {e}"))?;
    Ok(parsed.access_token)
}

pub async fn fetch_connected_email(access_token: &str) -> Option<String> {
    let cli = reqwest::Client::new();
    let resp = cli
        .get("https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)")
        .bearer_auth(access_token)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let about: GoogleAboutResp = resp.json().await.ok()?;
    about.user.and_then(|u| u.email_address)
}

pub async fn ensure_app_folder(
    access_token: &str,
    configured_folder_id: &str,
) -> Result<String, String> {
    let trimmed = configured_folder_id.trim();
    if !trimmed.is_empty() {
        return Ok(trimmed.to_string());
    }

    let cli = reqwest::Client::new();
    let list_resp = cli
        .get("https://www.googleapis.com/drive/v3/files")
        .bearer_auth(access_token)
        .query(&[
            (
                "q",
                "name = 'Oussama Cours' and mimeType = 'application/vnd.google-apps.folder' and trashed = false",
            ),
            ("fields", "files(id)"),
            ("pageSize", "1"),
        ])
        .send()
        .await
        .map_err(|e| format!("Recherche dossier Drive: {e}"))?;

    if list_resp.status().is_success() {
        if let Ok(list) = list_resp.json::<GoogleFileList>().await {
            if let Some(first) = list.files.and_then(|f| f.into_iter().next()) {
                return Ok(first.id);
            }
        }
    }

    // Create folder "Oussama Cours"
    let create_resp = cli
        .post("https://www.googleapis.com/drive/v3/files")
        .bearer_auth(access_token)
        .json(&json!({
            "name": "Oussama Cours",
            "mimeType": "application/vnd.google-apps.folder"
        }))
        .send()
        .await
        .map_err(|e| format!("Création dossier Drive: {e}"))?;

    if !create_resp.status().is_success() {
        let txt = create_resp.text().await.unwrap_or_default();
        return Err(format!("Impossible de créer le dossier Drive: {txt}"));
    }

    let created: GoogleFileResp = create_resp
        .json()
        .await
        .map_err(|e| format!("Réponse dossier Drive invalide: {e}"))?;
    Ok(created.id)
}

/// Upload bytes to Google Drive using the resumable upload protocol (supports large videos).
pub async fn upload_file_to_gdrive(
    cfg: &GoogleDriveConfig,
    filename: &str,
    mime_type: &str,
    bytes: Vec<u8>,
) -> Result<(String, Option<String>), String> {
    let access_token = get_access_token(cfg).await?;
    let folder_id = ensure_app_folder(&access_token, &cfg.folder_id).await?;
    let new_folder_opt = if cfg.folder_id.trim().is_empty() {
        Some(folder_id.clone())
    } else {
        None
    };

    let cli = reqwest::Client::new();
    let total_len = bytes.len();

    // 1. Start resumable upload session
    let init_resp = cli
        .post("https://www.googleapis.com/upload/drive/v3/files?uploadType=resumable&fields=id")
        .bearer_auth(&access_token)
        .header("X-Upload-Content-Type", mime_type)
        .header("X-Upload-Content-Length", total_len.to_string())
        .json(&json!({
            "name": filename,
            "parents": [folder_id]
        }))
        .send()
        .await
        .map_err(|e| format!("Init upload Drive: {e}"))?;

    if !init_resp.status().is_success() {
        let status = init_resp.status();
        let body = init_resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive init upload refusé ({status}): {body}"));
    }

    let upload_url = init_resp
        .headers()
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .ok_or_else(|| "URL d'upload Google Drive manquante.".to_string())?;

    // 2. PUT file bytes
    let put_resp = cli
        .put(&upload_url)
        .header(header::CONTENT_TYPE, mime_type)
        .header(header::CONTENT_LENGTH, total_len.to_string())
        .body(bytes)
        .send()
        .await
        .map_err(|e| format!("Envoi fichier Drive: {e}"))?;

    if !put_resp.status().is_success() {
        let status = put_resp.status();
        let body = put_resp.text().await.unwrap_or_default();
        return Err(format!("Upload Google Drive échoué ({status}): {body}"));
    }

    let uploaded: GoogleFileResp = put_resp
        .json()
        .await
        .map_err(|e| format!("Réponse upload Drive invalide: {e}"))?;

    Ok((uploaded.id, new_folder_opt))
}

/// Stream a file from Google Drive while forwarding HTTP Range requests for video seeking.
pub async fn stream_file_from_gdrive(
    cfg: &GoogleDriveConfig,
    file_id: &str,
    mime_type: &str,
    original_filename: &str,
    req_headers: &HeaderMap,
    as_attachment: bool,
) -> Response {
    let access_token = match get_access_token(cfg).await {
        Ok(t) => t,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, Json(json!({ "error": e }))).into_response();
        }
    };

    let url = format!("https://www.googleapis.com/drive/v3/files/{file_id}?alt=media");
    let mut req = reqwest::Client::new().get(&url).bearer_auth(&access_token);

    if !as_attachment {
        if let Some(range) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
            req = req.header(header::RANGE, range);
        }
    }

    let upstream = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("Erreur lecture Google Drive: {e}") })),
            )
                .into_response();
        }
    };

    if !upstream.status().is_success() && upstream.status() != StatusCode::PARTIAL_CONTENT {
        let status = upstream.status();
        return (
            StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY),
            Json(json!({ "error": format!("Google Drive HTTP {status}") })),
        )
            .into_response();
    }

    let disposition = if as_attachment {
        format!(
            "attachment; filename=\"{}\"",
            original_filename.replace('"', "_")
        )
    } else {
        format!(
            "inline; filename=\"{}\"",
            original_filename.replace('"', "_")
        )
    };

    let mut builder = Response::builder()
        .status(StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::OK))
        .header(header::CONTENT_TYPE, mime_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_DISPOSITION, disposition);

    if let Some(cr) = upstream.headers().get(header::CONTENT_RANGE) {
        builder = builder.header(header::CONTENT_RANGE, cr);
    }
    if let Some(cl) = upstream.headers().get(header::CONTENT_LENGTH) {
        builder = builder.header(header::CONTENT_LENGTH, cl);
    }

    let body = Body::from_stream(upstream.bytes_stream());
    builder
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

pub async fn delete_file_from_gdrive(cfg: &GoogleDriveConfig, file_id: &str) {
    if let Ok(access_token) = get_access_token(cfg).await {
        let url = format!("https://www.googleapis.com/drive/v3/files/{file_id}");
        let _ = reqwest::Client::new()
            .delete(&url)
            .bearer_auth(&access_token)
            .send()
            .await;
    }
}
