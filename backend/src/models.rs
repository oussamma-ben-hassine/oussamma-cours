use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignConfig {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub custom_accent: Option<String>,
}

fn default_theme() -> String {
    "obsidian-brass".to_string()
}

impl Default for DesignConfig {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            custom_accent: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPublic {
    pub id: i64,
    pub email: String,
    pub display_name: String,
    pub role: String, // "super-admin" | "admin" | "member"
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminUserSummary {
    pub id: i64,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub created_at: String,
    pub last_login_at: Option<String>,
    pub course_count: i64,
    pub material_count: i64,
    pub note_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityLogItem {
    pub id: i64,
    pub user_id: Option<i64>,
    pub user_email: String,
    pub user_name: String,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<i64>,
    pub target_title: Option<String>,
    pub details: String,
    pub ip_address: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourseSummary {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub category: String,
    pub level: String,
    pub cover_color: String,
    pub is_private: bool,
    pub author_id: i64,
    pub author_name: String,
    pub session_count: i64,
    pub video_count: i64,
    pub document_count: i64,
    pub note_count: i64,
    pub latest_session_date: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionItem {
    pub id: i64,
    pub course_id: i64,
    pub title: String,
    pub summary: String,
    pub session_date: String,
    pub duration_minutes: Option<i64>,
    pub author_id: i64,
    pub author_name: String,
    pub video_count: i64,
    pub document_count: i64,
    pub note_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialItem {
    pub id: i64,
    pub session_id: i64,
    pub course_id: i64,
    pub title: String,
    pub kind: String, // "video" | "document"
    pub is_private: bool,
    pub storage_backend: String, // "local" | "gdrive"
    pub original_filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub uploader_id: i64,
    pub uploader_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: i64,
    pub session_id: i64,
    pub course_id: i64,
    pub title: String,
    pub content: String,
    pub is_private: bool,
    pub storage_backend: String, // "local" | "gdrive"
    pub has_file: bool,
    pub original_filename: Option<String>,
    pub mime_type: Option<String>,
    pub size_bytes: Option<i64>,
    pub author_id: i64,
    pub author_name: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GoogleDriveConfig {
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
    #[serde(default)]
    pub folder_id: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub connected_email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSettings {
    #[serde(default = "default_storage_mode")]
    pub mode: String, // "local" | "gdrive"
    #[serde(default)]
    pub gdrive: GoogleDriveConfig,
}

fn default_storage_mode() -> String {
    "local".to_string()
}

impl Default for StorageSettings {
    fn default() -> Self {
        Self {
            mode: default_storage_mode(),
            gdrive: GoogleDriveConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthSettings {
    #[serde(default = "default_true")]
    pub local_auth_enabled: bool,
}

fn default_true() -> bool {
    true
}

impl Default for AuthSettings {
    fn default() -> Self {
        Self {
            local_auth_enabled: true,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RegisterPayload {
    pub email: String,
    pub display_name: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginPayload {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct CoursePayload {
    pub title: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub level: Option<String>,
    pub cover_color: Option<String>,
    pub is_private: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct SessionPayload {
    pub title: String,
    pub summary: Option<String>,
    pub session_date: String,
    pub duration_minutes: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct NotePayload {
    pub title: String,
    pub content: String,
    pub is_private: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRolePayload {
    pub role: String,
}

#[derive(Debug, Deserialize)]
pub struct TogglePrivacyPayload {
    pub is_private: bool,
}
