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
    pub role: String,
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
    pub has_file: bool,
    pub original_filename: Option<String>,
    pub mime_type: Option<String>,
    pub size_bytes: Option<i64>,
    pub author_id: i64,
    pub author_name: String,
    pub created_at: String,
    pub updated_at: String,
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
}
