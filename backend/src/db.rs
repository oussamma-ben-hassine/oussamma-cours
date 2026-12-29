use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use chrono::Utc;
use rusqlite::{params, Connection};
use tokio::sync::RwLock;

use crate::{auth::hash_password, models::DesignConfig};

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<Connection>>,
    pub storage_path: PathBuf,
    pub jwt_secret: String,
    pub public_base_url: String,
    pub oussamma_base_url: String,
    pub sso_client_id: String,
    pub sso_client_secret: String,
    pub sso_redirect_uri: String,
    pub allow_registration: bool,
    pub max_upload_bytes: usize,
    pub cached_design: Arc<RwLock<(DesignConfig, i64)>>,
}

impl AppState {
    pub fn sso_configured(&self) -> bool {
        !self.sso_client_id.trim().is_empty() && !self.sso_client_secret.trim().is_empty()
    }
}

pub fn init_db(db_path: &str) -> Result<Connection, String> {
    if let Some(parent) = std::path::Path::new(db_path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Failed creating db dir: {e}"))?;
        }
    }

    let conn = Connection::open(db_path).map_err(|e| format!("Failed opening SQLite: {e}"))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|e| format!("Failed setting PRAGMAs: {e}"))?;

    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            email TEXT NOT NULL UNIQUE COLLATE NOCASE,
            display_name TEXT NOT NULL,
            password_hash TEXT NOT NULL,
            role TEXT NOT NULL DEFAULT 'member',
            sso_subject TEXT,
            last_login_at TEXT,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS oidc_states (
            state TEXT PRIMARY KEY,
            code_verifier TEXT NOT NULL,
            nonce TEXT NOT NULL,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS activity_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id INTEGER,
            user_email TEXT NOT NULL,
            user_name TEXT NOT NULL,
            action TEXT NOT NULL,
            target_type TEXT,
            target_id INTEGER,
            target_title TEXT,
            details TEXT NOT NULL DEFAULT '',
            ip_address TEXT,
            created_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_logs_created_at
            ON activity_logs(created_at DESC);

        CREATE INDEX IF NOT EXISTS idx_logs_action
            ON activity_logs(action);

        CREATE TABLE IF NOT EXISTS courses (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            category TEXT NOT NULL DEFAULT 'Général',
            level TEXT NOT NULL DEFAULT 'Intermédiaire',
            cover_color TEXT NOT NULL DEFAULT '#c98a3a',
            is_private INTEGER NOT NULL DEFAULT 0,
            author_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS sessions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
            title TEXT NOT NULL,
            summary TEXT NOT NULL DEFAULT '',
            session_date TEXT NOT NULL,
            duration_minutes INTEGER,
            author_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_sessions_course_date
            ON sessions(course_id, session_date);

        CREATE TABLE IF NOT EXISTS materials (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
            course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
            title TEXT NOT NULL,
            kind TEXT NOT NULL,
            is_private INTEGER NOT NULL DEFAULT 0,
            storage_backend TEXT NOT NULL DEFAULT 'local',
            external_file_id TEXT,
            original_filename TEXT NOT NULL,
            stored_filename TEXT NOT NULL,
            mime_type TEXT NOT NULL,
            size_bytes INTEGER NOT NULL,
            uploader_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            created_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_materials_session ON materials(session_id);

        CREATE TABLE IF NOT EXISTS notes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
            course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
            title TEXT NOT NULL,
            content TEXT NOT NULL DEFAULT '',
            is_private INTEGER NOT NULL DEFAULT 0,
            storage_backend TEXT NOT NULL DEFAULT 'local',
            external_file_id TEXT,
            original_filename TEXT,
            stored_filename TEXT,
            mime_type TEXT,
            size_bytes INTEGER,
            author_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_notes_session ON notes(session_id);
        ",
    )
    .map_err(|e| format!("Failed creating schema: {e}"))?;

    // Safe migrations for existing databases
    let _ = conn.execute("ALTER TABLE users ADD COLUMN sso_subject TEXT", []);
    let _ = conn.execute("ALTER TABLE users ADD COLUMN last_login_at TEXT", []);
    let _ = conn.execute(
        "ALTER TABLE courses ADD COLUMN is_private INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE materials ADD COLUMN is_private INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE materials ADD COLUMN storage_backend TEXT NOT NULL DEFAULT 'local'",
        [],
    );
    let _ = conn.execute("ALTER TABLE materials ADD COLUMN external_file_id TEXT", []);
    let _ = conn.execute(
        "ALTER TABLE notes ADD COLUMN is_private INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE notes ADD COLUMN storage_backend TEXT NOT NULL DEFAULT 'local'",
        [],
    );
    let _ = conn.execute("ALTER TABLE notes ADD COLUMN external_file_id TEXT", []);

    Ok(conn)
}

pub fn get_setting<T: serde::de::DeserializeOwned>(
    conn: &Connection,
    key: &str,
) -> Option<T> {
    let raw: String = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| {
            r.get(0)
        })
        .ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn set_setting<T: serde::Serialize>(
    conn: &Connection,
    key: &str,
    val: &T,
) -> Result<(), String> {
    let raw = serde_json::to_string(val).map_err(|e| e.to_string())?;
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, raw, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn log_activity(
    conn: &Connection,
    user_id: Option<i64>,
    user_email: &str,
    user_name: &str,
    action: &str,
    target_type: Option<&str>,
    target_id: Option<i64>,
    target_title: Option<&str>,
    details: &str,
    ip_address: Option<&str>,
) {
    let now = Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO activity_logs
            (user_id, user_email, user_name, action, target_type, target_id, target_title, details, ip_address, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            user_id,
            user_email,
            user_name,
            action,
            target_type,
            target_id,
            target_title,
            details,
            ip_address,
            now
        ],
    );
}

pub fn seed_demo_if_empty(conn: &Connection) -> Result<(), String> {
    let user_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if user_count > 0 {
        return Ok(());
    }

    let now = Utc::now().to_rfc3339();
    let pw_hash = hash_password("admin1234")?;

    conn.execute(
        "INSERT INTO users (email, display_name, password_hash, role, created_at)
         VALUES (?1, ?2, ?3, 'admin', ?4)",
        params!["demo@oussamma.tn", "Oussama (Démo)", pw_hash, now],
    )
    .map_err(|e| e.to_string())?;
    let user_id = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO courses (title, description, category, level, cover_color, author_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            "Architecture Web Moderne & Rust",
            "Apprenez à concevoir et déployer des API rapides avec Rust Axum, SQLite WAL, React et Docker sur un VPS.",
            "Développement",
            "Intermédiaire",
            "#c98a3a",
            user_id,
            now
        ],
    )
    .map_err(|e| e.to_string())?;
    let c1 = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO sessions (course_id, title, summary, session_date, duration_minutes, author_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            c1,
            "Séance 1 — Fondamentaux Axum & Routing",
            "Découverte du serveur HTTP async, des extracteurs JSON/Multipart et de la structure modulaire.",
            "2026-12-15",
            90,
            user_id,
            now
        ],
    )
    .map_err(|e| e.to_string())?;
    let s1 = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO sessions (course_id, title, summary, session_date, duration_minutes, author_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            c1,
            "Séance 2 — Persistance SQLite WAL & Docker",
            "Modélisation des tables, requêtes paramétrées et déploiement multi-stage sur VPS Coolify.",
            "2026-12-22",
            105,
            user_id,
            now
        ],
    )
    .map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT INTO notes (session_id, course_id, title, content, author_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![
            s1,
            c1,
            "Résumé clé — Séance 1",
            "# Points essentiels\n\n- `Router::new().route(\"/api/health\", get(health))`\n- Utilisation de `State<AppState>` pour partager le pool SQLite et le répertoire de stockage.\n- Streaming vidéo fluide grâce à l'en-tête HTTP `Range` (`206 Partial Content`).\n",
            user_id,
            now
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}
