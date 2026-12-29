use std::{io::SeekFrom, path::PathBuf};

use axum::{
    body::Body,
    extract::{Multipart, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::{
    auth::{api_error, AuthUser},
    db::AppState,
    models::{
        CoursePayload, CourseSummary, MaterialItem, NoteItem, NotePayload, SessionItem,
        SessionPayload,
    },
};

type ApiResult = Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)>;

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "fichier".to_string()
    } else {
        trimmed.chars().take(120).collect()
    }
}

fn detect_kind(mime_type: &str, filename: &str) -> &'static str {
    if mime_type.starts_with("video/") {
        return "video";
    }
    let ext = std::path::Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if matches!(
        ext.as_str(),
        "mp4" | "webm" | "mov" | "mkv" | "m4v" | "avi" | "ogv"
    ) {
        "video"
    } else {
        "document"
    }
}

fn remove_stored_file(storage_path: &PathBuf, stored_name: &str) {
    let target = storage_path.join(stored_name);
    let _ = std::fs::remove_file(target);
}

#[derive(Deserialize)]
pub struct CourseQuery {
    pub q: Option<String>,
    pub category: Option<String>,
}

pub async fn list_courses_handler(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<CourseQuery>,
) -> ApiResult {
    let q = query.q.unwrap_or_default().trim().to_lowercase();
    let category = query.category.unwrap_or_default().trim().to_string();

    let (courses, categories) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let mut stmt = conn
            .prepare(
                "SELECT
                    c.id, c.title, c.description, c.category, c.level, c.cover_color,
                    c.author_id, u.display_name,
                    (SELECT COUNT(*) FROM sessions s WHERE s.course_id = c.id),
                    (SELECT COUNT(*) FROM materials m WHERE m.course_id = c.id AND m.kind = 'video'),
                    (SELECT COUNT(*) FROM materials m WHERE m.course_id = c.id AND m.kind = 'document'),
                    (SELECT COUNT(*) FROM notes n WHERE n.course_id = c.id),
                    (SELECT MAX(s.session_date) FROM sessions s WHERE s.course_id = c.id),
                    c.created_at, c.updated_at
                 FROM courses c
                 JOIN users u ON u.id = c.author_id
                 ORDER BY c.updated_at DESC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let all: Vec<CourseSummary> = stmt
            .query_map([], |r| {
                Ok(CourseSummary {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    description: r.get(2)?,
                    category: r.get(3)?,
                    level: r.get(4)?,
                    cover_color: r.get(5)?,
                    author_id: r.get(6)?,
                    author_name: r.get(7)?,
                    session_count: r.get(8)?,
                    video_count: r.get(9)?,
                    document_count: r.get(10)?,
                    note_count: r.get(11)?,
                    latest_session_date: r.get(12)?,
                    created_at: r.get(13)?,
                    updated_at: r.get(14)?,
                })
            })
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .collect();

        let filtered: Vec<CourseSummary> = all
            .into_iter()
            .filter(|c| {
                let match_q = q.is_empty()
                    || c.title.to_lowercase().contains(&q)
                    || c.description.to_lowercase().contains(&q)
                    || c.category.to_lowercase().contains(&q)
                    || c.author_name.to_lowercase().contains(&q);
                let match_cat = category.is_empty()
                    || category == "Toutes"
                    || c.category.eq_ignore_ascii_case(&category);
                match_q && match_cat
            })
            .collect();

        let mut cat_stmt = conn
            .prepare("SELECT DISTINCT category FROM courses ORDER BY category ASC")
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let cats: Vec<String> = cat_stmt
            .query_map([], |r| r.get(0))
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .collect();

        (filtered, cats)
    };

    Ok(Json(json!({ "courses": courses, "categories": categories })))
}

pub async fn create_course_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CoursePayload>,
) -> ApiResult {
    let title = payload.title.trim().to_string();
    if title.is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "Le titre du cours est requis."));
    }
    let description = payload.description.unwrap_or_default().trim().to_string();
    let category = payload
        .category
        .unwrap_or_else(|| "Général".to_string())
        .trim()
        .to_string();
    let category = if category.is_empty() {
        "Général".to_string()
    } else {
        category
    };
    let level = payload
        .level
        .unwrap_or_else(|| "Intermédiaire".to_string())
        .trim()
        .to_string();
    let cover_color = payload
        .cover_color
        .unwrap_or_else(|| "#c98a3a".to_string())
        .trim()
        .to_string();
    let now = Utc::now().to_rfc3339();

    let id = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        conn.execute(
            "INSERT INTO courses (title, description, category, level, cover_color, author_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![title, description, category, level, cover_color, auth.id, now],
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        conn.last_insert_rowid()
    };

    Ok(Json(json!({ "id": id, "ok": true })))
}

pub async fn get_course_handler(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(course_id): Path<i64>,
) -> ApiResult {
    let (course, sessions) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let course: CourseSummary = conn
            .query_row(
                "SELECT
                    c.id, c.title, c.description, c.category, c.level, c.cover_color,
                    c.author_id, u.display_name,
                    (SELECT COUNT(*) FROM sessions s WHERE s.course_id = c.id),
                    (SELECT COUNT(*) FROM materials m WHERE m.course_id = c.id AND m.kind = 'video'),
                    (SELECT COUNT(*) FROM materials m WHERE m.course_id = c.id AND m.kind = 'document'),
                    (SELECT COUNT(*) FROM notes n WHERE n.course_id = c.id),
                    (SELECT MAX(s.session_date) FROM sessions s WHERE s.course_id = c.id),
                    c.created_at, c.updated_at
                 FROM courses c
                 JOIN users u ON u.id = c.author_id
                 WHERE c.id = ?1",
                params![course_id],
                |r| {
                    Ok(CourseSummary {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        description: r.get(2)?,
                        category: r.get(3)?,
                        level: r.get(4)?,
                        cover_color: r.get(5)?,
                        author_id: r.get(6)?,
                        author_name: r.get(7)?,
                        session_count: r.get(8)?,
                        video_count: r.get(9)?,
                        document_count: r.get(10)?,
                        note_count: r.get(11)?,
                        latest_session_date: r.get(12)?,
                        created_at: r.get(13)?,
                        updated_at: r.get(14)?,
                    })
                },
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Cours introuvable."))?;

        let mut stmt = conn
            .prepare(
                "SELECT
                    s.id, s.course_id, s.title, s.summary, s.session_date, s.duration_minutes,
                    s.author_id, u.display_name,
                    (SELECT COUNT(*) FROM materials m WHERE m.session_id = s.id AND m.kind = 'video'),
                    (SELECT COUNT(*) FROM materials m WHERE m.session_id = s.id AND m.kind = 'document'),
                    (SELECT COUNT(*) FROM notes n WHERE n.session_id = s.id),
                    s.created_at, s.updated_at
                 FROM sessions s
                 JOIN users u ON u.id = s.author_id
                 WHERE s.course_id = ?1
                 ORDER BY s.session_date ASC, s.id ASC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let sessions: Vec<SessionItem> = stmt
            .query_map(params![course_id], |r| {
                Ok(SessionItem {
                    id: r.get(0)?,
                    course_id: r.get(1)?,
                    title: r.get(2)?,
                    summary: r.get(3)?,
                    session_date: r.get(4)?,
                    duration_minutes: r.get(5)?,
                    author_id: r.get(6)?,
                    author_name: r.get(7)?,
                    video_count: r.get(8)?,
                    document_count: r.get(9)?,
                    note_count: r.get(10)?,
                    created_at: r.get(11)?,
                    updated_at: r.get(12)?,
                })
            })
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .collect();

        (course, sessions)
    };

    Ok(Json(json!({ "course": course, "sessions": sessions })))
}

pub async fn update_course_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(course_id): Path<i64>,
    Json(payload): Json<CoursePayload>,
) -> ApiResult {
    let title = payload.title.trim().to_string();
    if title.is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "Le titre du cours est requis."));
    }
    let now = Utc::now().to_rfc3339();

    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

    let owner_id: i64 = conn
        .query_row(
            "SELECT author_id FROM courses WHERE id = ?1",
            params![course_id],
            |r| r.get(0),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Cours introuvable."))?;

    if owner_id != auth.id && !auth.is_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seul l'auteur ou un administrateur peut modifier ce cours.",
        ));
    }

    conn.execute(
        "UPDATE courses
         SET title = ?1, description = ?2, category = ?3, level = ?4, cover_color = ?5, updated_at = ?6
         WHERE id = ?7",
        params![
            title,
            payload.description.unwrap_or_default().trim(),
            payload.category.unwrap_or_else(|| "Général".to_string()).trim(),
            payload.level.unwrap_or_else(|| "Intermédiaire".to_string()).trim(),
            payload.cover_color.unwrap_or_else(|| "#c98a3a".to_string()).trim(),
            now,
            course_id
        ],
    )
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(json!({ "ok": true })))
}

pub async fn delete_course_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(course_id): Path<i64>,
) -> ApiResult {
    let files_to_delete: Vec<String> = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let owner_id: i64 = conn
            .query_row(
                "SELECT author_id FROM courses WHERE id = ?1",
                params![course_id],
                |r| r.get(0),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Cours introuvable."))?;

        if owner_id != auth.id && !auth.is_admin() {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "Seul l'auteur ou un administrateur peut supprimer ce cours.",
            ));
        }

        let mut files = Vec::new();
        if let Ok(mut stmt) = conn.prepare("SELECT stored_filename FROM materials WHERE course_id = ?1") {
            if let Ok(rows) = stmt.query_map(params![course_id], |r| r.get::<_, String>(0)) {
                files.extend(rows.filter_map(Result::ok));
            }
        }
        if let Ok(mut stmt) = conn.prepare(
            "SELECT stored_filename FROM notes WHERE course_id = ?1 AND stored_filename IS NOT NULL",
        ) {
            if let Ok(rows) = stmt.query_map(params![course_id], |r| r.get::<_, String>(0)) {
                files.extend(rows.filter_map(Result::ok));
            }
        }

        conn.execute("DELETE FROM courses WHERE id = ?1", params![course_id])
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        files
    };

    for f in files_to_delete {
        remove_stored_file(&state.storage_path, &f);
    }

    Ok(Json(json!({ "ok": true })))
}

pub async fn create_session_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(course_id): Path<i64>,
    Json(payload): Json<SessionPayload>,
) -> ApiResult {
    let title = payload.title.trim().to_string();
    let session_date = payload.session_date.trim().to_string();
    if title.is_empty() || session_date.is_empty() {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Le titre et la date de la séance sont requis.",
        ));
    }
    let summary = payload.summary.unwrap_or_default().trim().to_string();
    let now = Utc::now().to_rfc3339();

    let id = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM courses WHERE id = ?1",
                params![course_id],
                |r| r.get(0),
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        if exists == 0 {
            return Err(api_error(StatusCode::NOT_FOUND, "Cours introuvable."));
        }

        conn.execute(
            "INSERT INTO sessions (course_id, title, summary, session_date, duration_minutes, author_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![course_id, title, summary, session_date, payload.duration_minutes, auth.id, now],
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let new_id = conn.last_insert_rowid();
        let _ = conn.execute(
            "UPDATE courses SET updated_at = ?1 WHERE id = ?2",
            params![now, course_id],
        );
        new_id
    };

    Ok(Json(json!({ "id": id, "ok": true })))
}

pub async fn get_session_handler(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(session_id): Path<i64>,
) -> ApiResult {
    let (session, materials, notes) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let session: SessionItem = conn
            .query_row(
                "SELECT
                    s.id, s.course_id, s.title, s.summary, s.session_date, s.duration_minutes,
                    s.author_id, u.display_name,
                    (SELECT COUNT(*) FROM materials m WHERE m.session_id = s.id AND m.kind = 'video'),
                    (SELECT COUNT(*) FROM materials m WHERE m.session_id = s.id AND m.kind = 'document'),
                    (SELECT COUNT(*) FROM notes n WHERE n.session_id = s.id),
                    s.created_at, s.updated_at
                 FROM sessions s
                 JOIN users u ON u.id = s.author_id
                 WHERE s.id = ?1",
                params![session_id],
                |r| {
                    Ok(SessionItem {
                        id: r.get(0)?,
                        course_id: r.get(1)?,
                        title: r.get(2)?,
                        summary: r.get(3)?,
                        session_date: r.get(4)?,
                        duration_minutes: r.get(5)?,
                        author_id: r.get(6)?,
                        author_name: r.get(7)?,
                        video_count: r.get(8)?,
                        document_count: r.get(9)?,
                        note_count: r.get(10)?,
                        created_at: r.get(11)?,
                        updated_at: r.get(12)?,
                    })
                },
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Séance introuvable."))?;

        let mut m_stmt = conn
            .prepare(
                "SELECT m.id, m.session_id, m.course_id, m.title, m.kind, m.original_filename,
                        m.mime_type, m.size_bytes, m.uploader_id, u.display_name, m.created_at
                 FROM materials m
                 JOIN users u ON u.id = m.uploader_id
                 WHERE m.session_id = ?1
                 ORDER BY CASE m.kind WHEN 'video' THEN 0 ELSE 1 END, m.created_at DESC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let materials: Vec<MaterialItem> = m_stmt
            .query_map(params![session_id], |r| {
                Ok(MaterialItem {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    course_id: r.get(2)?,
                    title: r.get(3)?,
                    kind: r.get(4)?,
                    original_filename: r.get(5)?,
                    mime_type: r.get(6)?,
                    size_bytes: r.get(7)?,
                    uploader_id: r.get(8)?,
                    uploader_name: r.get(9)?,
                    created_at: r.get(10)?,
                })
            })
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .collect();

        let mut n_stmt = conn
            .prepare(
                "SELECT n.id, n.session_id, n.course_id, n.title, n.content,
                        n.original_filename, n.mime_type, n.size_bytes,
                        n.author_id, u.display_name, n.created_at, n.updated_at
                 FROM notes n
                 JOIN users u ON u.id = n.author_id
                 WHERE n.session_id = ?1
                 ORDER BY n.updated_at DESC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let notes: Vec<NoteItem> = n_stmt
            .query_map(params![session_id], |r| {
                let original_filename: Option<String> = r.get(5)?;
                Ok(NoteItem {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    course_id: r.get(2)?,
                    title: r.get(3)?,
                    content: r.get(4)?,
                    has_file: original_filename.is_some(),
                    original_filename,
                    mime_type: r.get(6)?,
                    size_bytes: r.get(7)?,
                    author_id: r.get(8)?,
                    author_name: r.get(9)?,
                    created_at: r.get(10)?,
                    updated_at: r.get(11)?,
                })
            })
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .collect();

        (session, materials, notes)
    };

    Ok(Json(json!({
        "session": session,
        "materials": materials,
        "notes": notes
    })))
}

pub async fn update_session_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(session_id): Path<i64>,
    Json(payload): Json<SessionPayload>,
) -> ApiResult {
    let title = payload.title.trim().to_string();
    let session_date = payload.session_date.trim().to_string();
    if title.is_empty() || session_date.is_empty() {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Le titre et la date de la séance sont requis.",
        ));
    }
    let now = Utc::now().to_rfc3339();

    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

    let (owner_id, course_id): (i64, i64) = conn
        .query_row(
            "SELECT author_id, course_id FROM sessions WHERE id = ?1",
            params![session_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Séance introuvable."))?;

    if owner_id != auth.id && !auth.is_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seul l'auteur ou un administrateur peut modifier cette séance.",
        ));
    }

    conn.execute(
        "UPDATE sessions
         SET title = ?1, summary = ?2, session_date = ?3, duration_minutes = ?4, updated_at = ?5
         WHERE id = ?6",
        params![
            title,
            payload.summary.unwrap_or_default().trim(),
            session_date,
            payload.duration_minutes,
            now,
            session_id
        ],
    )
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let _ = conn.execute(
        "UPDATE courses SET updated_at = ?1 WHERE id = ?2",
        params![now, course_id],
    );

    Ok(Json(json!({ "ok": true })))
}

pub async fn delete_session_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(session_id): Path<i64>,
) -> ApiResult {
    let files_to_delete: Vec<String> = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let owner_id: i64 = conn
            .query_row(
                "SELECT author_id FROM sessions WHERE id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Séance introuvable."))?;

        if owner_id != auth.id && !auth.is_admin() {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "Seul l'auteur ou un administrateur peut supprimer cette séance.",
            ));
        }

        let mut files = Vec::new();
        if let Ok(mut stmt) = conn.prepare("SELECT stored_filename FROM materials WHERE session_id = ?1") {
            if let Ok(rows) = stmt.query_map(params![session_id], |r| r.get::<_, String>(0)) {
                files.extend(rows.filter_map(Result::ok));
            }
        }
        if let Ok(mut stmt) = conn.prepare(
            "SELECT stored_filename FROM notes WHERE session_id = ?1 AND stored_filename IS NOT NULL",
        ) {
            if let Ok(rows) = stmt.query_map(params![session_id], |r| r.get::<_, String>(0)) {
                files.extend(rows.filter_map(Result::ok));
            }
        }

        conn.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        files
    };

    for f in files_to_delete {
        remove_stored_file(&state.storage_path, &f);
    }

    Ok(Json(json!({ "ok": true })))
}

pub async fn upload_material_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(session_id): Path<i64>,
    mut multipart: Multipart,
) -> ApiResult {
    let course_id: i64 = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        conn.query_row(
            "SELECT course_id FROM sessions WHERE id = ?1",
            params![session_id],
            |r| r.get(0),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Séance introuvable."))?
    };

    std::fs::create_dir_all(&state.storage_path)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut custom_title: Option<String> = None;
    let mut saved_ids: Vec<i64> = Vec::new();
    let now = Utc::now().to_rfc3339();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| api_error(StatusCode::BAD_REQUEST, format!("Erreur upload: {e}")))?
    {
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "title" {
            let txt = field.text().await.unwrap_or_default().trim().to_string();
            if !txt.is_empty() {
                custom_title = Some(txt);
            }
            continue;
        }

        if field_name == "file" || field_name == "files" {
            let raw_name = field
                .file_name()
                .map(str::to_string)
                .unwrap_or_else(|| "ressource".to_string());
            let original_filename = sanitize_filename(&raw_name);
            let mime_type = field
                .content_type()
                .map(str::to_string)
                .unwrap_or_else(|| {
                    mime_guess::from_path(&original_filename)
                        .first_or_octet_stream()
                        .to_string()
                });

            let ext = std::path::Path::new(&original_filename)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| format!(".{}", e.to_lowercase()))
                .unwrap_or_default();
            let stored_filename = format!("{}{}", Uuid::new_v4(), ext);
            let dest_path = state.storage_path.join(&stored_filename);

            let bytes = field
                .bytes()
                .await
                .map_err(|e| api_error(StatusCode::BAD_REQUEST, format!("Lecture fichier: {e}")))?;

            if bytes.is_empty() {
                continue;
            }
            if bytes.len() > state.max_upload_bytes {
                return Err(api_error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    format!(
                        "Fichier trop volumineux (max {} Mo).",
                        state.max_upload_bytes / (1024 * 1024)
                    ),
                ));
            }

            let size_bytes = bytes.len() as i64;
            tokio::fs::write(&dest_path, &bytes)
                .await
                .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

            let kind = detect_kind(&mime_type, &original_filename);
            let title = custom_title
                .clone()
                .unwrap_or_else(|| original_filename.clone());

            let conn = state
                .db
                .lock()
                .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

            conn.execute(
                "INSERT INTO materials
                    (session_id, course_id, title, kind, original_filename, stored_filename, mime_type, size_bytes, uploader_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    session_id,
                    course_id,
                    title,
                    kind,
                    original_filename,
                    stored_filename,
                    mime_type,
                    size_bytes,
                    auth.id,
                    now
                ],
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

            saved_ids.push(conn.last_insert_rowid());
            let _ = conn.execute(
                "UPDATE courses SET updated_at = ?1 WHERE id = ?2",
                params![now, course_id],
            );
        }
    }

    if saved_ids.is_empty() {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Aucun fichier valide n'a été reçu.",
        ));
    }

    Ok(Json(json!({ "ok": true, "ids": saved_ids })))
}

async fn serve_file_with_range(
    path: PathBuf,
    mime_type: &str,
    original_filename: &str,
    headers: &HeaderMap,
    as_attachment: bool,
) -> Response {
    let mut file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Fichier introuvable sur le serveur." })),
            )
                .into_response();
        }
    };

    let total_size = match file.metadata().await {
        Ok(m) => m.len(),
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Impossible de lire les métadonnées." })),
            )
                .into_response();
        }
    };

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

    if !as_attachment {
        if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
            if let Some(spec) = range_val.strip_prefix("bytes=") {
                let mut parts = spec.split('-');
                let start_str = parts.next().unwrap_or("").trim();
                let end_str = parts.next().unwrap_or("").trim();

                if let Ok(start) = start_str.parse::<u64>() {
                    let end = if end_str.is_empty() {
                        (total_size - 1).min(start + 8 * 1024 * 1024 - 1)
                    } else {
                        end_str
                            .parse::<u64>()
                            .unwrap_or(total_size.saturating_sub(1))
                            .min(total_size.saturating_sub(1))
                    };

                    if start <= end && start < total_size {
                        let len = end - start + 1;
                        if file.seek(SeekFrom::Start(start)).await.is_ok() {
                            let stream = ReaderStream::new(file.take(len));
                            return Response::builder()
                                .status(StatusCode::PARTIAL_CONTENT)
                                .header(header::CONTENT_TYPE, mime_type)
                                .header(header::ACCEPT_RANGES, "bytes")
                                .header(
                                    header::CONTENT_RANGE,
                                    format!("bytes {start}-{end}/{total_size}"),
                                )
                                .header(header::CONTENT_LENGTH, len.to_string())
                                .header(header::CONTENT_DISPOSITION, disposition)
                                .body(Body::from_stream(stream))
                                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
                        }
                    }
                }
            }
        }
    }

    let stream = ReaderStream::new(file);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, total_size.to_string())
        .header(header::CONTENT_DISPOSITION, disposition)
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

pub async fn stream_material_handler(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(material_id): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let info = {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => {
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error").into_response()
            }
        };
        conn.query_row(
            "SELECT stored_filename, original_filename, mime_type FROM materials WHERE id = ?1",
            params![material_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
    };

    let (stored, orig, mime) = match info {
        Ok(v) => v,
        Err(_) => return api_error(StatusCode::NOT_FOUND, "Ressource introuvable.").into_response(),
    };

    serve_file_with_range(state.storage_path.join(stored), &mime, &orig, &headers, false).await
}

pub async fn download_material_handler(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(material_id): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let info = {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => {
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error").into_response()
            }
        };
        conn.query_row(
            "SELECT stored_filename, original_filename, mime_type FROM materials WHERE id = ?1",
            params![material_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
    };

    let (stored, orig, mime) = match info {
        Ok(v) => v,
        Err(_) => return api_error(StatusCode::NOT_FOUND, "Ressource introuvable.").into_response(),
    };

    serve_file_with_range(state.storage_path.join(stored), &mime, &orig, &headers, true).await
}

pub async fn delete_material_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(material_id): Path<i64>,
) -> ApiResult {
    let stored = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let (owner_id, stored_filename): (i64, String) = conn
            .query_row(
                "SELECT uploader_id, stored_filename FROM materials WHERE id = ?1",
                params![material_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Ressource introuvable."))?;

        if owner_id != auth.id && !auth.is_admin() {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "Seul l'auteur ou un administrateur peut supprimer cette ressource.",
            ));
        }

        conn.execute("DELETE FROM materials WHERE id = ?1", params![material_id])
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        stored_filename
    };

    remove_stored_file(&state.storage_path, &stored);
    Ok(Json(json!({ "ok": true })))
}

pub async fn create_note_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(session_id): Path<i64>,
    Json(payload): Json<NotePayload>,
) -> ApiResult {
    let title = payload.title.trim().to_string();
    let content = payload.content;
    if title.is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "Le titre de la note est requis."));
    }
    let now = Utc::now().to_rfc3339();

    let id = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let course_id: i64 = conn
            .query_row(
                "SELECT course_id FROM sessions WHERE id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Séance introuvable."))?;

        conn.execute(
            "INSERT INTO notes (session_id, course_id, title, content, author_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![session_id, course_id, title, content, auth.id, now],
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let new_id = conn.last_insert_rowid();
        let _ = conn.execute(
            "UPDATE courses SET updated_at = ?1 WHERE id = ?2",
            params![now, course_id],
        );
        new_id
    };

    Ok(Json(json!({ "id": id, "ok": true })))
}

pub async fn upload_note_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(session_id): Path<i64>,
    mut multipart: Multipart,
) -> ApiResult {
    let course_id: i64 = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        conn.query_row(
            "SELECT course_id FROM sessions WHERE id = ?1",
            params![session_id],
            |r| r.get(0),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Séance introuvable."))?
    };

    std::fs::create_dir_all(&state.storage_path)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut title_opt: Option<String> = None;
    let mut content_text = String::new();
    let mut uploaded: Option<(String, String, String, i64)> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| api_error(StatusCode::BAD_REQUEST, format!("Erreur upload: {e}")))?
    {
        match field.name().unwrap_or("") {
            "title" => {
                let t = field.text().await.unwrap_or_default().trim().to_string();
                if !t.is_empty() {
                    title_opt = Some(t);
                }
            }
            "content" => {
                content_text = field.text().await.unwrap_or_default();
            }
            "file" => {
                let raw_name = field
                    .file_name()
                    .map(str::to_string)
                    .unwrap_or_else(|| "note.txt".to_string());
                let original_filename = sanitize_filename(&raw_name);
                let mime_type = field
                    .content_type()
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        mime_guess::from_path(&original_filename)
                            .first_or_octet_stream()
                            .to_string()
                    });

                let ext = std::path::Path::new(&original_filename)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| format!(".{}", e.to_lowercase()))
                    .unwrap_or_default();
                let stored_filename = format!("note_{}{}", Uuid::new_v4(), ext);
                let dest = state.storage_path.join(&stored_filename);

                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| api_error(StatusCode::BAD_REQUEST, e.to_string()))?;

                if !bytes.is_empty() {
                    if bytes.len() > state.max_upload_bytes {
                        return Err(api_error(
                            StatusCode::PAYLOAD_TOO_LARGE,
                            "Fichier de note trop volumineux.",
                        ));
                    }
                    tokio::fs::write(&dest, &bytes)
                        .await
                        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

                    // Auto-populate preview content for plain text/markdown notes
                    if content_text.trim().is_empty()
                        && (mime_type.starts_with("text/")
                            || ext == ".md"
                            || ext == ".txt")
                    {
                        if let Ok(s) = std::str::from_utf8(&bytes) {
                            content_text = s.chars().take(50_000).collect();
                        }
                    }

                    uploaded = Some((
                        original_filename,
                        stored_filename,
                        mime_type,
                        bytes.len() as i64,
                    ));
                }
            }
            _ => {}
        }
    }

    let (orig, stored, mime, size) = uploaded
        .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, "Aucun fichier de note fourni."))?;
    let title = title_opt.unwrap_or_else(|| orig.clone());
    let now = Utc::now().to_rfc3339();

    let id = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        conn.execute(
            "INSERT INTO notes
                (session_id, course_id, title, content, original_filename, stored_filename, mime_type, size_bytes, author_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            params![session_id, course_id, title, content_text, orig, stored, mime, size, auth.id, now],
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        conn.last_insert_rowid()
    };

    Ok(Json(json!({ "id": id, "ok": true })))
}

pub async fn update_note_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(note_id): Path<i64>,
    Json(payload): Json<NotePayload>,
) -> ApiResult {
    let title = payload.title.trim().to_string();
    if title.is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "Le titre de la note est requis."));
    }
    let now = Utc::now().to_rfc3339();

    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

    let owner_id: i64 = conn
        .query_row(
            "SELECT author_id FROM notes WHERE id = ?1",
            params![note_id],
            |r| r.get(0),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Note introuvable."))?;

    if owner_id != auth.id && !auth.is_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seul l'auteur ou un administrateur peut modifier cette note.",
        ));
    }

    conn.execute(
        "UPDATE notes SET title = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
        params![title, payload.content, now, note_id],
    )
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(json!({ "ok": true })))
}

pub async fn download_note_handler(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(note_id): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let row = {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => {
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error").into_response()
            }
        };
        conn.query_row(
            "SELECT title, content, original_filename, stored_filename, mime_type FROM notes WHERE id = ?1",
            params![note_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            },
        )
    };

    let (title, content, orig, stored, mime) = match row {
        Ok(v) => v,
        Err(_) => return api_error(StatusCode::NOT_FOUND, "Note introuvable.").into_response(),
    };

    if let (Some(stored_name), Some(orig_name)) = (stored, orig) {
        let mime_str = mime.unwrap_or_else(|| "application/octet-stream".to_string());
        return serve_file_with_range(
            state.storage_path.join(stored_name),
            &mime_str,
            &orig_name,
            &headers,
            true,
        )
        .await;
    }

    let safe_name = format!("{}.md", sanitize_filename(&title).replace(' ', "_"));
    let body_text = format!("# {title}\n\n{content}\n");
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/markdown; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{safe_name}\""),
        )
        .body(Body::from(body_text))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

pub async fn delete_note_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(note_id): Path<i64>,
) -> ApiResult {
    let stored_opt = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let (owner_id, stored_filename): (i64, Option<String>) = conn
            .query_row(
                "SELECT author_id, stored_filename FROM notes WHERE id = ?1",
                params![note_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Note introuvable."))?;

        if owner_id != auth.id && !auth.is_admin() {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "Seul l'auteur ou un administrateur peut supprimer cette note.",
            ));
        }

        conn.execute("DELETE FROM notes WHERE id = ?1", params![note_id])
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        stored_filename
    };

    if let Some(f) = stored_opt {
        remove_stored_file(&state.storage_path, &f);
    }

    Ok(Json(json!({ "ok": true })))
}
