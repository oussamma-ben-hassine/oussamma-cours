mod auth;
mod db;
mod gdrive;
mod models;
mod routes;
mod theme;

use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use axum::{
    extract::DefaultBodyLimit,
    routing::{delete, get, post, put},
    Json, Router,
};
use serde_json::json;
use tokio::sync::RwLock;
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::{
    auth::{
        login_handler, me_handler, register_handler, sso_callback_handler, sso_start_handler,
    },
    db::{init_db, seed_demo_if_empty, AppState},
    models::DesignConfig,
    routes::{
        admin_courses_handler, admin_create_user_handler, admin_delete_user_handler,
        admin_gdrive_callback_handler, admin_gdrive_disconnect_handler, admin_gdrive_start_handler,
        admin_gdrive_test_handler, admin_get_settings_handler, admin_logs_handler,
        admin_update_auth_settings_handler, admin_update_storage_settings_handler,
        admin_update_user_role_handler, admin_users_handler, create_course_handler, create_note_handler, create_session_handler, delete_course_handler,
        delete_material_handler, delete_note_handler, delete_session_handler,
        download_material_handler, download_note_handler, get_course_handler, get_session_handler,
        list_courses_handler, stream_material_handler, toggle_course_privacy_handler,
        toggle_material_privacy_handler, toggle_note_privacy_handler, update_course_handler,
        update_note_handler, update_session_handler, upload_material_handler, upload_note_handler,
    },
    theme::bootstrap_handler,
};

async fn health_handler() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "service": "oussamma-cours" }))
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "oussamma_cours_server=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8102);
    let db_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "./data/cours.db".to_string());
    let storage_path = PathBuf::from(
        std::env::var("STORAGE_PATH").unwrap_or_else(|_| "./data/files".to_string()),
    );
    let jwt_secret = std::env::var("JWT_SECRET")
        .unwrap_or_else(|_| "dev-secret-change-in-production-min-32-chars".to_string());
    let public_base_url = std::env::var("PUBLIC_BASE_URL")
        .unwrap_or_else(|_| format!("http://localhost:{port}"));
    let oussamma_base_url =
        std::env::var("OUSSAMMA_BASE_URL").unwrap_or_else(|_| "https://oussamma.tn".to_string());
    let sso_client_id = std::env::var("OUSSAMMA_SSO_CLIENT_ID").unwrap_or_default();
    let sso_client_secret = std::env::var("OUSSAMMA_SSO_CLIENT_SECRET").unwrap_or_default();
    let sso_redirect_uri = std::env::var("OUSSAMMA_SSO_REDIRECT_URI").unwrap_or_else(|_| {
        format!("{}/callback", public_base_url.trim_end_matches('/'))
    });
    let allow_registration = std::env::var("ALLOW_REGISTRATION")
        .map(|v| v != "false" && v != "0")
        .unwrap_or(true);
    let seed_demo = std::env::var("SEED_DEMO")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let max_upload_mb: usize = std::env::var("MAX_UPLOAD_MB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    let frontend_dist =
        std::env::var("FRONTEND_DIST").unwrap_or_else(|_| "../frontend/dist".to_string());

    std::fs::create_dir_all(&storage_path).expect("Failed to create STORAGE_PATH");
    let conn = init_db(&db_path).expect("Failed to initialize SQLite database");

    if seed_demo {
        if let Err(e) = seed_demo_if_empty(&conn) {
            tracing::warn!("Demo seed skipped/failed: {e}");
        }
    }

    let state = AppState {
        db: Arc::new(Mutex::new(conn)),
        storage_path,
        jwt_secret,
        public_base_url,
        oussamma_base_url,
        sso_client_id,
        sso_client_secret,
        sso_redirect_uri,
        allow_registration,
        max_upload_bytes: max_upload_mb * 1024 * 1024,
        cached_design: Arc::new(RwLock::new((DesignConfig::default(), 0))),
    };

    let max_body = max_upload_mb * 1024 * 1024 + 8 * 1024 * 1024;
    let index_file = PathBuf::from(&frontend_dist).join("index.html");
    let spa_service = ServeDir::new(&frontend_dist).not_found_service(ServeFile::new(index_file));

    let app = Router::new()
        .route("/api/health", get(health_handler))
        .route("/api/bootstrap", get(bootstrap_handler))
        // Auth & SSO (oussamma.tn OIDC)
        .route("/api/auth/register", post(register_handler))
        .route("/api/auth/login", post(login_handler))
        .route("/api/auth/me", get(me_handler))
        .route("/api/auth/sso/oussamma/start", get(sso_start_handler))
        .route("/api/auth/sso/oussamma/callback", get(sso_callback_handler))
        .route("/callback", get(sso_callback_handler))
        // Courses
        .route("/api/courses", get(list_courses_handler).post(create_course_handler))
        .route(
            "/api/courses/{id}",
            get(get_course_handler)
                .put(update_course_handler)
                .delete(delete_course_handler),
        )
        .route(
            "/api/courses/{id}/privacy",
            put(toggle_course_privacy_handler),
        )
        .route(
            "/api/courses/{id}/sessions",
            post(create_session_handler),
        )
        // Sessions
        .route(
            "/api/sessions/{id}",
            get(get_session_handler)
                .put(update_session_handler)
                .delete(delete_session_handler),
        )
        // Materials (videos & documents)
        .route(
            "/api/sessions/{id}/materials",
            post(upload_material_handler),
        )
        .route("/api/materials/{id}/stream", get(stream_material_handler))
        .route(
            "/api/materials/{id}/download",
            get(download_material_handler),
        )
        .route(
            "/api/materials/{id}/privacy",
            put(toggle_material_privacy_handler),
        )
        .route("/api/materials/{id}", delete(delete_material_handler))
        // Notes (markdown text & downloadable files)
        .route("/api/sessions/{id}/notes", post(create_note_handler))
        .route("/api/sessions/{id}/notes/upload", post(upload_note_handler))
        .route(
            "/api/notes/{id}",
            put(update_note_handler).delete(delete_note_handler),
        )
        .route("/api/notes/{id}/privacy", put(toggle_note_privacy_handler))
        .route("/api/notes/{id}/download", get(download_note_handler))
        // Super-Admin Management
        .route("/api/admin/logs", get(admin_logs_handler))
        .route(
            "/api/admin/users",
            get(admin_users_handler).post(admin_create_user_handler),
        )
        .route(
            "/api/admin/users/{id}/role",
            put(admin_update_user_role_handler),
        )
        .route("/api/admin/users/{id}", delete(admin_delete_user_handler))
        .route("/api/admin/courses", get(admin_courses_handler))
        // Super-Admin Settings (Auth & Google Drive Storage)
        .route("/api/admin/settings", get(admin_get_settings_handler))
        .route(
            "/api/admin/settings/auth",
            put(admin_update_auth_settings_handler),
        )
        .route(
            "/api/admin/settings/storage",
            put(admin_update_storage_settings_handler),
        )
        .route(
            "/api/admin/storage/gdrive/start",
            get(admin_gdrive_start_handler),
        )
        .route(
            "/api/admin/storage/gdrive/callback",
            get(admin_gdrive_callback_handler),
        )
        .route(
            "/api/admin/storage/gdrive/test",
            post(admin_gdrive_test_handler),
        )
        .route(
            "/api/admin/storage/gdrive/disconnect",
            post(admin_gdrive_disconnect_handler),
        )
        .fallback_service(spa_service)
        .layer(DefaultBodyLimit::max(max_body))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("Oussama Cours listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed to bind port");
    axum::serve(listener, app).await.expect("Server error");
}
