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
    auth::{api_error, extract_ip, AuthUser},
    db::{log_activity, AppState},
    models::{
        ActivityLogItem, AdminUserSummary, CoursePayload, CourseSummary, MaterialItem, NoteItem,
        NotePayload, SessionItem, SessionPayload, TogglePrivacyPayload, UpdateRolePayload,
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
    let _ = std::fs::remove_file(storage_path.join(stored_name));
}

fn can_access_private(is_private: bool, owner_id: i64, auth: &AuthUser) -> bool {
    !is_private || owner_id == auth.id || auth.is_super_admin()
}

fn check_course_access(
    conn: &rusqlite::Connection,
    course_id: i64,
    auth: &AuthUser,
) -> Result<(String, i64, bool), (StatusCode, Json<serde_json::Value>)> {
    let (title, author_id, is_private): (String, i64, i64) = conn
        .query_row(
            "SELECT title, author_id, is_private FROM courses WHERE id = ?1",
            params![course_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Cours introuvable."))?;

    let priv_bool = is_private != 0;
    if !can_access_private(priv_bool, author_id, auth) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Ce cours est privé. Seul son propriétaire et le Super-Admin peuvent y accéder.",
        ));
    }
    Ok((title, author_id, priv_bool))
}

#[derive(Deserialize)]
pub struct CourseQuery {
    pub q: Option<String>,
    pub category: Option<String>,
}

pub async fn list_courses_handler(
    State(state): State<AppState>,
    auth: AuthUser,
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
                    c.is_private, c.author_id, u.display_name,
                    (SELECT COUNT(*) FROM sessions s WHERE s.course_id = c.id),
                    (SELECT COUNT(*) FROM materials m WHERE m.course_id = c.id AND m.kind = 'video' AND (m.is_private = 0 OR m.uploader_id = ?1 OR ?2 = 1)),
                    (SELECT COUNT(*) FROM materials m WHERE m.course_id = c.id AND m.kind = 'document' AND (m.is_private = 0 OR m.uploader_id = ?1 OR ?2 = 1)),
                    (SELECT COUNT(*) FROM notes n WHERE n.course_id = c.id AND (n.is_private = 0 OR n.author_id = ?1 OR ?2 = 1)),
                    (SELECT MAX(s.session_date) FROM sessions s WHERE s.course_id = c.id),
                    c.created_at, c.updated_at
                 FROM courses c
                 JOIN users u ON u.id = c.author_id
                 WHERE c.is_private = 0 OR c.author_id = ?1 OR ?2 = 1
                 ORDER BY c.updated_at DESC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let is_super: i64 = if auth.is_super_admin() { 1 } else { 0 };
        let all: Vec<CourseSummary> = stmt
            .query_map(params![auth.id, is_super], |r| {
                Ok(CourseSummary {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    description: r.get(2)?,
                    category: r.get(3)?,
                    level: r.get(4)?,
                    cover_color: r.get(5)?,
                    is_private: r.get::<_, i64>(6)? != 0,
                    author_id: r.get(7)?,
                    author_name: r.get(8)?,
                    session_count: r.get(9)?,
                    video_count: r.get(10)?,
                    document_count: r.get(11)?,
                    note_count: r.get(12)?,
                    latest_session_date: r.get(13)?,
                    created_at: r.get(14)?,
                    updated_at: r.get(15)?,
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
            .prepare(
                "SELECT DISTINCT category FROM courses
                 WHERE is_private = 0 OR author_id = ?1 OR ?2 = 1
                 ORDER BY category ASC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let cats: Vec<String> = cat_stmt
            .query_map(params![auth.id, is_super], |r| r.get(0))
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
    headers: HeaderMap,
    Json(payload): Json<CoursePayload>,
) -> ApiResult {
    // Only admin and super-admin can create courses
    if !auth.is_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seuls les administrateurs et le Super-Admin peuvent créer un cours.",
        ));
    }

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
    let is_private: i64 = if payload.is_private.unwrap_or(false) { 1 } else { 0 };
    let now = Utc::now().to_rfc3339();
    let ip = extract_ip(&headers);

    let id = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        conn.execute(
            "INSERT INTO courses (title, description, category, level, cover_color, is_private, author_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![title, description, category, level, cover_color, is_private, auth.id, now],
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let new_id = conn.last_insert_rowid();

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "create_course",
            Some("course"),
            Some(new_id),
            Some(&title),
            if is_private == 1 {
                "Cours créé (Privé)"
            } else {
                "Cours créé (Public)"
            },
            ip.as_deref(),
        );
        new_id
    };

    Ok(Json(json!({ "id": id, "ok": true })))
}

pub async fn get_course_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(course_id): Path<i64>,
) -> ApiResult {
    let is_super: i64 = if auth.is_super_admin() { 1 } else { 0 };
    let ip = extract_ip(&headers);

    let (course, sessions) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let (course_title, _, _) = check_course_access(&conn, course_id, &auth)?;

        let course: CourseSummary = conn
            .query_row(
                "SELECT
                    c.id, c.title, c.description, c.category, c.level, c.cover_color,
                    c.is_private, c.author_id, u.display_name,
                    (SELECT COUNT(*) FROM sessions s WHERE s.course_id = c.id),
                    (SELECT COUNT(*) FROM materials m WHERE m.course_id = c.id AND m.kind = 'video' AND (m.is_private = 0 OR m.uploader_id = ?2 OR ?3 = 1)),
                    (SELECT COUNT(*) FROM materials m WHERE m.course_id = c.id AND m.kind = 'document' AND (m.is_private = 0 OR m.uploader_id = ?2 OR ?3 = 1)),
                    (SELECT COUNT(*) FROM notes n WHERE n.course_id = c.id AND (n.is_private = 0 OR n.author_id = ?2 OR ?3 = 1)),
                    (SELECT MAX(s.session_date) FROM sessions s WHERE s.course_id = c.id),
                    c.created_at, c.updated_at
                 FROM courses c
                 JOIN users u ON u.id = c.author_id
                 WHERE c.id = ?1",
                params![course_id, auth.id, is_super],
                |r| {
                    Ok(CourseSummary {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        description: r.get(2)?,
                        category: r.get(3)?,
                        level: r.get(4)?,
                        cover_color: r.get(5)?,
                        is_private: r.get::<_, i64>(6)? != 0,
                        author_id: r.get(7)?,
                        author_name: r.get(8)?,
                        session_count: r.get(9)?,
                        video_count: r.get(10)?,
                        document_count: r.get(11)?,
                        note_count: r.get(12)?,
                        latest_session_date: r.get(13)?,
                        created_at: r.get(14)?,
                        updated_at: r.get(15)?,
                    })
                },
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Cours introuvable."))?;

        let mut stmt = conn
            .prepare(
                "SELECT
                    s.id, s.course_id, s.title, s.summary, s.session_date, s.duration_minutes,
                    s.author_id, u.display_name,
                    (SELECT COUNT(*) FROM materials m WHERE m.session_id = s.id AND m.kind = 'video' AND (m.is_private = 0 OR m.uploader_id = ?2 OR ?3 = 1)),
                    (SELECT COUNT(*) FROM materials m WHERE m.session_id = s.id AND m.kind = 'document' AND (m.is_private = 0 OR m.uploader_id = ?2 OR ?3 = 1)),
                    (SELECT COUNT(*) FROM notes n WHERE n.session_id = s.id AND (n.is_private = 0 OR n.author_id = ?2 OR ?3 = 1)),
                    s.created_at, s.updated_at
                 FROM sessions s
                 JOIN users u ON u.id = s.author_id
                 WHERE s.course_id = ?1
                 ORDER BY s.session_date ASC, s.id ASC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let sessions: Vec<SessionItem> = stmt
            .query_map(params![course_id, auth.id, is_super], |r| {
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

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "view_course",
            Some("course"),
            Some(course_id),
            Some(&course_title),
            "Consultation du cours",
            ip.as_deref(),
        );

        (course, sessions)
    };

    Ok(Json(json!({ "course": course, "sessions": sessions })))
}

pub async fn update_course_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(course_id): Path<i64>,
    Json(payload): Json<CoursePayload>,
) -> ApiResult {
    let title = payload.title.trim().to_string();
    if title.is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "Le titre du cours est requis."));
    }
    let now = Utc::now().to_rfc3339();
    let ip = extract_ip(&headers);

    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

    let (owner_id, current_private): (i64, i64) = conn
        .query_row(
            "SELECT author_id, is_private FROM courses WHERE id = ?1",
            params![course_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Cours introuvable."))?;

    if owner_id != auth.id && !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seul le propriétaire ou le Super-Admin peut modifier ce cours.",
        ));
    }

    let next_private: i64 = payload
        .is_private
        .map(|b| if b { 1 } else { 0 })
        .unwrap_or(current_private);

    conn.execute(
        "UPDATE courses
         SET title = ?1, description = ?2, category = ?3, level = ?4, cover_color = ?5, is_private = ?6, updated_at = ?7
         WHERE id = ?8",
        params![
            title,
            payload.description.unwrap_or_default().trim(),
            payload.category.unwrap_or_else(|| "Général".to_string()).trim(),
            payload.level.unwrap_or_else(|| "Intermédiaire".to_string()).trim(),
            payload.cover_color.unwrap_or_else(|| "#c98a3a".to_string()).trim(),
            next_private,
            now,
            course_id
        ],
    )
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    log_activity(
        &conn,
        Some(auth.id),
        &auth.email,
        &auth.display_name,
        "update_course",
        Some("course"),
        Some(course_id),
        Some(&title),
        if next_private == 1 {
            "Cours mis à jour (Privé)"
        } else {
            "Cours mis à jour (Public)"
        },
        ip.as_deref(),
    );

    Ok(Json(json!({ "ok": true })))
}

pub async fn toggle_course_privacy_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(course_id): Path<i64>,
    Json(payload): Json<TogglePrivacyPayload>,
) -> ApiResult {
    let ip = extract_ip(&headers);
    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

    let (title, owner_id): (String, i64) = conn
        .query_row(
            "SELECT title, author_id FROM courses WHERE id = ?1",
            params![course_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Cours introuvable."))?;

    if owner_id != auth.id && !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seul le propriétaire ou le Super-Admin peut modifier la visibilité de ce cours.",
        ));
    }

    let priv_val: i64 = if payload.is_private { 1 } else { 0 };
    conn.execute(
        "UPDATE courses SET is_private = ?1, updated_at = ?2 WHERE id = ?3",
        params![priv_val, Utc::now().to_rfc3339(), course_id],
    )
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    log_activity(
        &conn,
        Some(auth.id),
        &auth.email,
        &auth.display_name,
        "toggle_privacy",
        Some("course"),
        Some(course_id),
        Some(&title),
        if payload.is_private {
            "Cours passé en Privé"
        } else {
            "Cours passé en Public"
        },
        ip.as_deref(),
    );

    Ok(Json(json!({ "ok": true, "is_private": payload.is_private })))
}

pub async fn delete_course_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(course_id): Path<i64>,
) -> ApiResult {
    let ip = extract_ip(&headers);
    let files_to_delete: Vec<String> = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let (title, owner_id): (String, i64) = conn
            .query_row(
                "SELECT title, author_id FROM courses WHERE id = ?1",
                params![course_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Cours introuvable."))?;

        if owner_id != auth.id && !auth.is_super_admin() {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "Seul le propriétaire ou le Super-Admin peut supprimer ce cours.",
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

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "delete_course",
            Some("course"),
            Some(course_id),
            Some(&title),
            "Cours supprimé",
            ip.as_deref(),
        );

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
    headers: HeaderMap,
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
    let ip = extract_ip(&headers);

    let id = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        check_course_access(&conn, course_id, &auth)?;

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

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "create_session",
            Some("session"),
            Some(new_id),
            Some(&title),
            &format!("Séance ajoutée (date: {session_date})"),
            ip.as_deref(),
        );
        new_id
    };

    Ok(Json(json!({ "id": id, "ok": true })))
}

pub async fn get_session_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(session_id): Path<i64>,
) -> ApiResult {
    let is_super: i64 = if auth.is_super_admin() { 1 } else { 0 };
    let ip = extract_ip(&headers);

    let (session, materials, notes) = {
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

        check_course_access(&conn, course_id, &auth)?;

        let session: SessionItem = conn
            .query_row(
                "SELECT
                    s.id, s.course_id, s.title, s.summary, s.session_date, s.duration_minutes,
                    s.author_id, u.display_name,
                    (SELECT COUNT(*) FROM materials m WHERE m.session_id = s.id AND m.kind = 'video' AND (m.is_private = 0 OR m.uploader_id = ?2 OR ?3 = 1)),
                    (SELECT COUNT(*) FROM materials m WHERE m.session_id = s.id AND m.kind = 'document' AND (m.is_private = 0 OR m.uploader_id = ?2 OR ?3 = 1)),
                    (SELECT COUNT(*) FROM notes n WHERE n.session_id = s.id AND (n.is_private = 0 OR n.author_id = ?2 OR ?3 = 1)),
                    s.created_at, s.updated_at
                 FROM sessions s
                 JOIN users u ON u.id = s.author_id
                 WHERE s.id = ?1",
                params![session_id, auth.id, is_super],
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
                "SELECT m.id, m.session_id, m.course_id, m.title, m.kind, m.is_private, m.storage_backend,
                        m.original_filename, m.mime_type, m.size_bytes, m.uploader_id, u.display_name, m.created_at
                 FROM materials m
                 JOIN users u ON u.id = m.uploader_id
                 WHERE m.session_id = ?1 AND (m.is_private = 0 OR m.uploader_id = ?2 OR ?3 = 1)
                 ORDER BY CASE m.kind WHEN 'video' THEN 0 ELSE 1 END, m.created_at DESC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let materials: Vec<MaterialItem> = m_stmt
            .query_map(params![session_id, auth.id, is_super], |r| {
                Ok(MaterialItem {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    course_id: r.get(2)?,
                    title: r.get(3)?,
                    kind: r.get(4)?,
                    is_private: r.get::<_, i64>(5)? != 0,
                    storage_backend: r.get(6)?,
                    original_filename: r.get(7)?,
                    mime_type: r.get(8)?,
                    size_bytes: r.get(9)?,
                    uploader_id: r.get(10)?,
                    uploader_name: r.get(11)?,
                    created_at: r.get(12)?,
                })
            })
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .collect();

        let mut n_stmt = conn
            .prepare(
                "SELECT n.id, n.session_id, n.course_id, n.title, n.content, n.is_private, n.storage_backend,
                        n.original_filename, n.mime_type, n.size_bytes,
                        n.author_id, u.display_name, n.created_at, n.updated_at
                 FROM notes n
                 JOIN users u ON u.id = n.author_id
                 WHERE n.session_id = ?1 AND (n.is_private = 0 OR n.author_id = ?2 OR ?3 = 1)
                 ORDER BY n.updated_at DESC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let notes: Vec<NoteItem> = n_stmt
            .query_map(params![session_id, auth.id, is_super], |r| {
                let original_filename: Option<String> = r.get(7)?;
                Ok(NoteItem {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    course_id: r.get(2)?,
                    title: r.get(3)?,
                    content: r.get(4)?,
                    is_private: r.get::<_, i64>(5)? != 0,
                    storage_backend: r.get(6)?,
                    has_file: original_filename.is_some(),
                    original_filename,
                    mime_type: r.get(8)?,
                    size_bytes: r.get(9)?,
                    author_id: r.get(10)?,
                    author_name: r.get(11)?,
                    created_at: r.get(12)?,
                    updated_at: r.get(13)?,
                })
            })
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .collect();

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "view_session",
            Some("session"),
            Some(session_id),
            Some(&session.title),
            &format!("Ouverture séance ({})", session.session_date),
            ip.as_deref(),
        );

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

    if owner_id != auth.id && !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seul le propriétaire ou le Super-Admin peut modifier cette séance.",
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
    headers: HeaderMap,
    Path(session_id): Path<i64>,
) -> ApiResult {
    let ip = extract_ip(&headers);
    let files_to_delete: Vec<String> = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let (title, owner_id): (String, i64) = conn
            .query_row(
                "SELECT title, author_id FROM sessions WHERE id = ?1",
                params![session_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Séance introuvable."))?;

        if owner_id != auth.id && !auth.is_super_admin() {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "Seul le propriétaire ou le Super-Admin peut supprimer cette séance.",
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

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "delete_session",
            Some("session"),
            Some(session_id),
            Some(&title),
            "Séance supprimée",
            ip.as_deref(),
        );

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
    headers: HeaderMap,
    Path(session_id): Path<i64>,
    mut multipart: Multipart,
) -> ApiResult {
    let ip = extract_ip(&headers);
    let course_id: i64 = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        let cid: i64 = conn
            .query_row(
                "SELECT course_id FROM sessions WHERE id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Séance introuvable."))?;
        check_course_access(&conn, cid, &auth)?;
        cid
    };

    std::fs::create_dir_all(&state.storage_path)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut custom_title: Option<String> = None;
    let mut is_private: i64 = 0;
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
        if field_name == "is_private" {
            let txt = field.text().await.unwrap_or_default().trim().to_lowercase();
            is_private = if txt == "true" || txt == "1" { 1 } else { 0 };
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
            let storage_cfg = state
                .db
                .lock()
                .ok()
                .map(|c| crate::gdrive::load_storage_settings(&c))
                .unwrap_or_default();

            let (storage_backend, external_file_id): (&str, Option<String>) =
                if storage_cfg.mode == "gdrive"
                    && !storage_cfg.gdrive.refresh_token.trim().is_empty()
                {
                    let (file_id, new_folder) = crate::gdrive::upload_file_to_gdrive(
                        &storage_cfg.gdrive,
                        &original_filename,
                        &mime_type,
                        bytes.to_vec(),
                    )
                    .await
                    .map_err(|e| api_error(StatusCode::BAD_GATEWAY, e))?;

                    if let Some(fid) = new_folder {
                        if let Ok(c) = state.db.lock() {
                            let mut next = storage_cfg.clone();
                            next.gdrive.folder_id = fid;
                            let _ = crate::gdrive::save_storage_settings(&c, &next);
                        }
                    }
                    ("gdrive", Some(file_id))
                } else {
                    tokio::fs::write(&dest_path, &bytes)
                        .await
                        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
                    ("local", None)
                };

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
                    (session_id, course_id, title, kind, is_private, storage_backend, external_file_id, original_filename, stored_filename, mime_type, size_bytes, uploader_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    session_id,
                    course_id,
                    title,
                    kind,
                    is_private,
                    storage_backend,
                    external_file_id,
                    original_filename,
                    stored_filename,
                    mime_type,
                    size_bytes,
                    auth.id,
                    now
                ],
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

            let mid = conn.last_insert_rowid();
            saved_ids.push(mid);
            let _ = conn.execute(
                "UPDATE courses SET updated_at = ?1 WHERE id = ?2",
                params![now, course_id],
            );

            log_activity(
                &conn,
                Some(auth.id),
                &auth.email,
                &auth.display_name,
                "upload_material",
                Some(kind),
                Some(mid),
                Some(&title),
                &format!(
                    "{} ({} octets, {}, {})",
                    original_filename,
                    size_bytes,
                    if is_private == 1 { "Privé" } else { "Public" },
                    if storage_backend == "gdrive" { "Google Drive" } else { "VPS" }
                ),
                ip.as_deref(),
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
    auth: AuthUser,
    Path(material_id): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let ip = extract_ip(&headers);
    let range_hdr = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let should_log_view = range_hdr.is_empty() || range_hdr.starts_with("bytes=0-");

    let (stored, orig, mime, backend, ext_id, gdrive_cfg) = {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => {
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error").into_response()
            }
        };
        let row = conn.query_row(
            "SELECT course_id, title, kind, is_private, uploader_id, stored_filename, original_filename, mime_type, storage_backend, external_file_id
             FROM materials WHERE id = ?1",
            params![material_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? != 0,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, Option<String>>(9)?,
                ))
            },
        );
        match row {
            Ok((cid, title, kind, is_priv, uploader_id, stored, orig, mime, backend, ext_id)) => {
                if let Err(e) = check_course_access(&conn, cid, &auth) {
                    return e.into_response();
                }
                if !can_access_private(is_priv, uploader_id, &auth) {
                    return api_error(
                        StatusCode::FORBIDDEN,
                        "Cette ressource est privée.",
                    )
                    .into_response();
                }
                if should_log_view {
                    log_activity(
                        &conn,
                        Some(auth.id),
                        &auth.email,
                        &auth.display_name,
                        "view_material",
                        Some(&kind),
                        Some(material_id),
                        Some(&title),
                        &format!("Visionnage / lecture ({orig})"),
                        ip.as_deref(),
                    );
                }
                let gcfg = crate::gdrive::load_storage_settings(&conn).gdrive;
                (stored, orig, mime, backend, ext_id, gcfg)
            }
            Err(_) => {
                return api_error(StatusCode::NOT_FOUND, "Ressource introuvable.").into_response()
            }
        }
    };

    if backend == "gdrive" {
        if let Some(fid) = ext_id {
            return crate::gdrive::stream_file_from_gdrive(
                &gdrive_cfg,
                &fid,
                &mime,
                &orig,
                &headers,
                false,
            )
            .await;
        }
    }

    serve_file_with_range(
        state.storage_path.join(stored),
        &mime,
        &orig,
        &headers,
        false,
    )
    .await
}

pub async fn download_material_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(material_id): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let ip = extract_ip(&headers);
    let (stored, orig, mime, backend, ext_id, gdrive_cfg) = {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => {
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error").into_response()
            }
        };
        let row = conn.query_row(
            "SELECT course_id, title, kind, is_private, uploader_id, stored_filename, original_filename, mime_type, storage_backend, external_file_id
             FROM materials WHERE id = ?1",
            params![material_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? != 0,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, Option<String>>(9)?,
                ))
            },
        );
        match row {
            Ok((cid, title, kind, is_priv, uploader_id, stored, orig, mime, backend, ext_id)) => {
                if let Err(e) = check_course_access(&conn, cid, &auth) {
                    return e.into_response();
                }
                if !can_access_private(is_priv, uploader_id, &auth) {
                    return api_error(StatusCode::FORBIDDEN, "Cette ressource est privée.")
                        .into_response();
                }
                log_activity(
                    &conn,
                    Some(auth.id),
                    &auth.email,
                    &auth.display_name,
                    "download_material",
                    Some(&kind),
                    Some(material_id),
                    Some(&title),
                    &format!("Téléchargement ({orig})"),
                    ip.as_deref(),
                );
                let gcfg = crate::gdrive::load_storage_settings(&conn).gdrive;
                (stored, orig, mime, backend, ext_id, gcfg)
            }
            Err(_) => {
                return api_error(StatusCode::NOT_FOUND, "Ressource introuvable.").into_response()
            }
        }
    };

    if backend == "gdrive" {
        if let Some(fid) = ext_id {
            return crate::gdrive::stream_file_from_gdrive(
                &gdrive_cfg,
                &fid,
                &mime,
                &orig,
                &headers,
                true,
            )
            .await;
        }
    }

    serve_file_with_range(
        state.storage_path.join(stored),
        &mime,
        &orig,
        &headers,
        true,
    )
    .await
}

pub async fn toggle_material_privacy_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(material_id): Path<i64>,
    Json(payload): Json<TogglePrivacyPayload>,
) -> ApiResult {
    let ip = extract_ip(&headers);
    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

    let (title, kind, owner_id): (String, String, i64) = conn
        .query_row(
            "SELECT title, kind, uploader_id FROM materials WHERE id = ?1",
            params![material_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Ressource introuvable."))?;

    if owner_id != auth.id && !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seul le propriétaire ou le Super-Admin peut modifier la visibilité.",
        ));
    }

    let priv_val: i64 = if payload.is_private { 1 } else { 0 };
    conn.execute(
        "UPDATE materials SET is_private = ?1 WHERE id = ?2",
        params![priv_val, material_id],
    )
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    log_activity(
        &conn,
        Some(auth.id),
        &auth.email,
        &auth.display_name,
        "toggle_privacy",
        Some(&kind),
        Some(material_id),
        Some(&title),
        if payload.is_private {
            "Ressource passée en Privé"
        } else {
            "Ressource passée en Public"
        },
        ip.as_deref(),
    );

    Ok(Json(json!({ "ok": true, "is_private": payload.is_private })))
}

pub async fn delete_material_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(material_id): Path<i64>,
) -> ApiResult {
    let ip = extract_ip(&headers);
    let (stored, backend, ext_id, gdrive_cfg) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let (title, kind, owner_id, stored_filename, backend, ext_id): (
            String,
            String,
            i64,
            String,
            String,
            Option<String>,
        ) = conn
            .query_row(
                "SELECT title, kind, uploader_id, stored_filename, storage_backend, external_file_id FROM materials WHERE id = ?1",
                params![material_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Ressource introuvable."))?;

        if owner_id != auth.id && !auth.is_super_admin() {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "Seul le propriétaire ou le Super-Admin peut supprimer cette ressource.",
            ));
        }

        conn.execute("DELETE FROM materials WHERE id = ?1", params![material_id])
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "delete_material",
            Some(&kind),
            Some(material_id),
            Some(&title),
            "Ressource supprimée",
            ip.as_deref(),
        );

        let gcfg = crate::gdrive::load_storage_settings(&conn).gdrive;
        (stored_filename, backend, ext_id, gcfg)
    };

    if backend == "gdrive" {
        if let Some(fid) = ext_id {
            crate::gdrive::delete_file_from_gdrive(&gdrive_cfg, &fid).await;
        }
    } else {
        remove_stored_file(&state.storage_path, &stored);
    }
    Ok(Json(json!({ "ok": true })))
}

pub async fn create_note_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(session_id): Path<i64>,
    Json(payload): Json<NotePayload>,
) -> ApiResult {
    let title = payload.title.trim().to_string();
    let content = payload.content;
    if title.is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "Le titre de la note est requis."));
    }
    let is_private: i64 = if payload.is_private.unwrap_or(false) { 1 } else { 0 };
    let now = Utc::now().to_rfc3339();
    let ip = extract_ip(&headers);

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

        check_course_access(&conn, course_id, &auth)?;

        conn.execute(
            "INSERT INTO notes (session_id, course_id, title, content, is_private, author_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![session_id, course_id, title, content, is_private, auth.id, now],
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let new_id = conn.last_insert_rowid();
        let _ = conn.execute(
            "UPDATE courses SET updated_at = ?1 WHERE id = ?2",
            params![now, course_id],
        );

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "create_note",
            Some("note"),
            Some(new_id),
            Some(&title),
            if is_private == 1 {
                "Note créée (Privée)"
            } else {
                "Note créée (Publique)"
            },
            ip.as_deref(),
        );
        new_id
    };

    Ok(Json(json!({ "id": id, "ok": true })))
}

pub async fn upload_note_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(session_id): Path<i64>,
    mut multipart: Multipart,
) -> ApiResult {
    let ip = extract_ip(&headers);
    let course_id: i64 = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        let cid: i64 = conn
            .query_row(
                "SELECT course_id FROM sessions WHERE id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Séance introuvable."))?;
        check_course_access(&conn, cid, &auth)?;
        cid
    };

    std::fs::create_dir_all(&state.storage_path)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut title_opt: Option<String> = None;
    let mut content_text = String::new();
    let mut is_private: i64 = 0;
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
            "is_private" => {
                let txt = field.text().await.unwrap_or_default().trim().to_lowercase();
                is_private = if txt == "true" || txt == "1" { 1 } else { 0 };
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

                    if content_text.trim().is_empty()
                        && (mime_type.starts_with("text/") || ext == ".md" || ext == ".txt")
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
                (session_id, course_id, title, content, is_private, original_filename, stored_filename, mime_type, size_bytes, author_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
            params![session_id, course_id, title, content_text, is_private, orig, stored, mime, size, auth.id, now],
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let nid = conn.last_insert_rowid();
        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "upload_note",
            Some("note"),
            Some(nid),
            Some(&title),
            &format!("{orig} ({size} octets)"),
            ip.as_deref(),
        );
        nid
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

    let (owner_id, current_private): (i64, i64) = conn
        .query_row(
            "SELECT author_id, is_private FROM notes WHERE id = ?1",
            params![note_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Note introuvable."))?;

    if owner_id != auth.id && !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seul le propriétaire ou le Super-Admin peut modifier cette note.",
        ));
    }

    let next_private: i64 = payload
        .is_private
        .map(|b| if b { 1 } else { 0 })
        .unwrap_or(current_private);

    conn.execute(
        "UPDATE notes SET title = ?1, content = ?2, is_private = ?3, updated_at = ?4 WHERE id = ?5",
        params![title, payload.content, next_private, now, note_id],
    )
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(json!({ "ok": true })))
}

pub async fn toggle_note_privacy_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(note_id): Path<i64>,
    Json(payload): Json<TogglePrivacyPayload>,
) -> ApiResult {
    let ip = extract_ip(&headers);
    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

    let (title, owner_id): (String, i64) = conn
        .query_row(
            "SELECT title, author_id FROM notes WHERE id = ?1",
            params![note_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Note introuvable."))?;

    if owner_id != auth.id && !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Seul le propriétaire ou le Super-Admin peut modifier la visibilité de cette note.",
        ));
    }

    let priv_val: i64 = if payload.is_private { 1 } else { 0 };
    conn.execute(
        "UPDATE notes SET is_private = ?1, updated_at = ?2 WHERE id = ?3",
        params![priv_val, Utc::now().to_rfc3339(), note_id],
    )
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    log_activity(
        &conn,
        Some(auth.id),
        &auth.email,
        &auth.display_name,
        "toggle_privacy",
        Some("note"),
        Some(note_id),
        Some(&title),
        if payload.is_private {
            "Note passée en Privée"
        } else {
            "Note passée en Publique"
        },
        ip.as_deref(),
    );

    Ok(Json(json!({ "ok": true, "is_private": payload.is_private })))
}

pub async fn download_note_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(note_id): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let ip = extract_ip(&headers);
    let row = {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => {
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error").into_response()
            }
        };
        let res = conn.query_row(
            "SELECT course_id, author_id, is_private, title, content, original_filename, stored_filename, mime_type
             FROM notes WHERE id = ?1",
            params![note_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)? != 0,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<String>>(7)?,
                ))
            },
        );
        match res {
            Ok((cid, owner_id, is_priv, title, content, orig, stored, mime)) => {
                if let Err(e) = check_course_access(&conn, cid, &auth) {
                    return e.into_response();
                }
                if !can_access_private(is_priv, owner_id, &auth) {
                    return api_error(StatusCode::FORBIDDEN, "Cette note est privée.")
                        .into_response();
                }
                log_activity(
                    &conn,
                    Some(auth.id),
                    &auth.email,
                    &auth.display_name,
                    "download_note",
                    Some("note"),
                    Some(note_id),
                    Some(&title),
                    orig.as_deref().unwrap_or("Export Markdown"),
                    ip.as_deref(),
                );
                (title, content, orig, stored, mime)
            }
            Err(_) => {
                return api_error(StatusCode::NOT_FOUND, "Note introuvable.").into_response()
            }
        }
    };

    let (title, content, orig, stored, mime) = row;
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
    headers: HeaderMap,
    Path(note_id): Path<i64>,
) -> ApiResult {
    let ip = extract_ip(&headers);
    let stored_opt = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let (title, owner_id, stored_filename): (String, i64, Option<String>) = conn
            .query_row(
                "SELECT title, author_id, stored_filename FROM notes WHERE id = ?1",
                params![note_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| api_error(StatusCode::NOT_FOUND, "Note introuvable."))?;

        if owner_id != auth.id && !auth.is_super_admin() {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "Seul le propriétaire ou le Super-Admin peut supprimer cette note.",
            ));
        }

        conn.execute("DELETE FROM notes WHERE id = ?1", params![note_id])
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "delete_note",
            Some("note"),
            Some(note_id),
            Some(&title),
            "Note supprimée",
            ip.as_deref(),
        );

        stored_filename
    };

    if let Some(f) = stored_opt {
        remove_stored_file(&state.storage_path, &f);
    }

    Ok(Json(json!({ "ok": true })))
}

// ============================================================================
// SUPER-ADMIN MANAGEMENT (Users, Courses, Activity Logs)
// ============================================================================

#[derive(Deserialize)]
pub struct LogsQuery {
    pub action: Option<String>,
    pub q: Option<String>,
    pub limit: Option<i64>,
}

pub async fn admin_logs_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<LogsQuery>,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    let action = query.action.unwrap_or_default().trim().to_string();
    let q = query.q.unwrap_or_default().trim().to_lowercase();
    let limit = query.limit.unwrap_or(250).clamp(1, 1000);

    let logs: Vec<ActivityLogItem> = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let mut stmt = conn
            .prepare(
                "SELECT id, user_id, user_email, user_name, action, target_type, target_id,
                        target_title, details, ip_address, created_at
                 FROM activity_logs
                 ORDER BY id DESC
                 LIMIT ?1",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let res: Vec<ActivityLogItem> = stmt
            .query_map(params![limit], |r| {
                Ok(ActivityLogItem {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    user_email: r.get(2)?,
                    user_name: r.get(3)?,
                    action: r.get(4)?,
                    target_type: r.get(5)?,
                    target_id: r.get(6)?,
                    target_title: r.get(7)?,
                    details: r.get(8)?,
                    ip_address: r.get(9)?,
                    created_at: r.get(10)?,
                })
            })
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .filter(|l| {
                let match_action = action.is_empty() || action == "all" || l.action == action;
                let match_q = q.is_empty()
                    || l.user_name.to_lowercase().contains(&q)
                    || l.user_email.to_lowercase().contains(&q)
                    || l.action.to_lowercase().contains(&q)
                    || l.details.to_lowercase().contains(&q)
                    || l.target_title
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&q);
                match_action && match_q
            })
            .collect();
        res
    };

    Ok(Json(json!({ "logs": logs })))
}

#[derive(Debug, Deserialize)]
pub struct AdminCreateUserPayload {
    pub email: String,
    pub display_name: String,
    pub password: String,
    pub role: Option<String>,
}

pub async fn admin_create_user_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Json(payload): Json<AdminCreateUserPayload>,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    let email = payload.email.trim().to_lowercase();
    let display_name = payload.display_name.trim().to_string();
    let password = payload.password;
    let role = payload.role.unwrap_or_else(|| "member".to_string());
    if !matches!(role.as_str(), "super-admin" | "admin" | "member") {
        return Err(api_error(StatusCode::BAD_REQUEST, "Rôle invalide."));
    }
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

    let pw_hash = crate::auth::hash_password(&password)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let now = Utc::now().to_rfc3339();
    let ip = extract_ip(&headers);

    let uid = {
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

        conn.execute(
            "INSERT INTO users (email, display_name, password_hash, role, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![email, display_name, pw_hash, role, now],
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let new_id = conn.last_insert_rowid();
        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "create_user",
            Some("user"),
            Some(new_id),
            Some(&display_name),
            &format!("Compte créé par Super-Admin ({email}, rôle: {role})"),
            ip.as_deref(),
        );
        new_id
    };

    Ok(Json(json!({ "ok": true, "id": uid })))
}

pub async fn admin_users_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    let users: Vec<AdminUserSummary> = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let mut stmt = conn
            .prepare(
                "SELECT
                    u.id, u.email, u.display_name, u.role, u.created_at, u.last_login_at,
                    (SELECT COUNT(*) FROM courses c WHERE c.author_id = u.id),
                    (SELECT COUNT(*) FROM materials m WHERE m.uploader_id = u.id),
                    (SELECT COUNT(*) FROM notes n WHERE n.author_id = u.id)
                 FROM users u
                 ORDER BY u.id ASC",
            )
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let res: Vec<AdminUserSummary> = stmt
            .query_map([], |r| {
                Ok(AdminUserSummary {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    display_name: r.get(2)?,
                    role: r.get(3)?,
                    created_at: r.get(4)?,
                    last_login_at: r.get(5)?,
                    course_count: r.get(6)?,
                    material_count: r.get(7)?,
                    note_count: r.get(8)?,
                })
            })
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .collect();
        res
    };

    Ok(Json(json!({ "users": users })))
}

pub async fn admin_update_user_role_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(user_id): Path<i64>,
    Json(payload): Json<UpdateRolePayload>,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    let role = payload.role.trim();
    if !matches!(role, "super-admin" | "admin" | "member") {
        return Err(api_error(StatusCode::BAD_REQUEST, "Rôle invalide."));
    }

    let ip = extract_ip(&headers);
    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

    let (target_email, target_name): (String, String) = conn
        .query_row(
            "SELECT email, display_name FROM users WHERE id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Utilisateur introuvable."))?;

    conn.execute(
        "UPDATE users SET role = ?1 WHERE id = ?2",
        params![role, user_id],
    )
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    log_activity(
        &conn,
        Some(auth.id),
        &auth.email,
        &auth.display_name,
        "update_user_role",
        Some("user"),
        Some(user_id),
        Some(&target_name),
        &format!("Rôle de {target_email} changé en {role}"),
        ip.as_deref(),
    );

    Ok(Json(json!({ "ok": true })))
}

pub async fn admin_delete_user_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(user_id): Path<i64>,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }
    if user_id == auth.id {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Vous ne pouvez pas supprimer votre propre compte.",
        ));
    }

    let ip = extract_ip(&headers);
    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

    let (target_email, target_name): (String, String) = conn
        .query_row(
            "SELECT email, display_name FROM users WHERE id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| api_error(StatusCode::NOT_FOUND, "Utilisateur introuvable."))?;

    conn.execute("DELETE FROM users WHERE id = ?1", params![user_id])
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    log_activity(
        &conn,
        Some(auth.id),
        &auth.email,
        &auth.display_name,
        "delete_user",
        Some("user"),
        Some(user_id),
        Some(&target_name),
        &format!("Compte supprimé ({target_email})"),
        ip.as_deref(),
    );

    Ok(Json(json!({ "ok": true })))
}

pub async fn admin_courses_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    let courses: Vec<CourseSummary> = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;

        let mut stmt = conn
            .prepare(
                "SELECT
                    c.id, c.title, c.description, c.category, c.level, c.cover_color,
                    c.is_private, c.author_id, u.display_name,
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

        let res: Vec<CourseSummary> = stmt
            .query_map([], |r| {
                Ok(CourseSummary {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    description: r.get(2)?,
                    category: r.get(3)?,
                    level: r.get(4)?,
                    cover_color: r.get(5)?,
                    is_private: r.get::<_, i64>(6)? != 0,
                    author_id: r.get(7)?,
                    author_name: r.get(8)?,
                    session_count: r.get(9)?,
                    video_count: r.get(10)?,
                    document_count: r.get(11)?,
                    note_count: r.get(12)?,
                    latest_session_date: r.get(13)?,
                    created_at: r.get(14)?,
                    updated_at: r.get(15)?,
                })
            })
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .filter_map(Result::ok)
            .collect();
        res
    };

    Ok(Json(json!({ "courses": courses })))
}

// ============================================================================
// SUPER-ADMIN SETTINGS (Local Auth Toggle & Google Drive Storage)
// ============================================================================

#[derive(Debug, Deserialize)]
pub struct UpdateAuthSettingsPayload {
    pub local_auth_enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateStorageSettingsPayload {
    pub mode: String, // "local" | "gdrive"
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub folder_id: Option<String>,
}

pub async fn admin_get_settings_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    let (storage, auth_cfg) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        let st = crate::gdrive::load_storage_settings(&conn);
        let ac = crate::db::get_setting::<crate::models::AuthSettings>(
            &conn,
            crate::gdrive::AUTH_SETTINGS_KEY,
        )
        .unwrap_or_default();
        (st, ac)
    };

    Ok(Json(json!({
        "auth": {
            "local_auth_enabled": auth_cfg.local_auth_enabled,
            "sso_enabled": state.sso_configured(),
        },
        "storage": {
            "mode": storage.mode,
            "gdrive": {
                "client_id": storage.gdrive.client_id,
                "has_client_secret": !storage.gdrive.client_secret.trim().is_empty(),
                "folder_id": storage.gdrive.folder_id,
                "connected": !storage.gdrive.refresh_token.trim().is_empty(),
                "connected_email": storage.gdrive.connected_email,
                "redirect_uri": crate::gdrive::gdrive_redirect_uri(&state.public_base_url),
            }
        }
    })))
}

pub async fn admin_update_auth_settings_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Json(payload): Json<UpdateAuthSettingsPayload>,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    if !payload.local_auth_enabled && !state.sso_configured() {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Impossible de désactiver l'authentification locale tant que le SSO oussamma.tn n'est pas configuré.",
        ));
    }

    let ip = extract_ip(&headers);
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        let cfg = crate::models::AuthSettings {
            local_auth_enabled: payload.local_auth_enabled,
        };
        crate::db::set_setting(&conn, crate::gdrive::AUTH_SETTINGS_KEY, &cfg)
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "update_settings",
            Some("auth"),
            None,
            Some("Authentification locale"),
            if payload.local_auth_enabled {
                "Authentification sans SSO activée"
            } else {
                "Authentification sans SSO désactivée (SSO uniquement)"
            },
            ip.as_deref(),
        );
    }

    Ok(Json(json!({ "ok": true, "local_auth_enabled": payload.local_auth_enabled })))
}

pub async fn admin_update_storage_settings_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Json(payload): Json<UpdateStorageSettingsPayload>,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    let mode = if payload.mode == "gdrive" {
        "gdrive".to_string()
    } else {
        "local".to_string()
    };

    let ip = extract_ip(&headers);
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        let mut cfg = crate::gdrive::load_storage_settings(&conn);

        if mode == "gdrive" && cfg.gdrive.refresh_token.trim().is_empty() {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                "Connectez d'abord votre compte Google Drive avant d'activer ce mode.",
            ));
        }

        cfg.mode = mode.clone();
        if let Some(cid) = payload.client_id {
            cfg.gdrive.client_id = cid.trim().to_string();
        }
        if let Some(secret) = payload.client_secret {
            if !secret.trim().is_empty() {
                cfg.gdrive.client_secret = secret.trim().to_string();
            }
        }
        if let Some(fid) = payload.folder_id {
            cfg.gdrive.folder_id = fid.trim().to_string();
        }

        crate::gdrive::save_storage_settings(&conn, &cfg)
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;

        log_activity(
            &conn,
            Some(auth.id),
            &auth.email,
            &auth.display_name,
            "update_settings",
            Some("storage"),
            None,
            Some("Stockage"),
            &format!("Mode de stockage: {}", mode),
            ip.as_deref(),
        );
    }

    Ok(Json(json!({ "ok": true, "mode": mode })))
}

pub async fn admin_gdrive_start_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Response {
    use axum::response::Redirect;
    if !auth.is_super_admin() {
        return Redirect::to("/?admin_tab=settings&gdrive_error=forbidden").into_response();
    }

    let cfg = match state.db.lock() {
        Ok(c) => crate::gdrive::load_storage_settings(&c).gdrive,
        Err(_) => return Redirect::to("/?admin_tab=settings&gdrive_error=db_error").into_response(),
    };

    if cfg.client_id.trim().is_empty() || cfg.client_secret.trim().is_empty() {
        return Redirect::to("/?admin_tab=settings&gdrive_error=missing_credentials")
            .into_response();
    }

    let gstate = format!("gd_{}", Uuid::new_v4().simple());
    if let Ok(conn) = state.db.lock() {
        let _ = conn.execute(
            "INSERT INTO oidc_states (state, code_verifier, nonce, created_at)
             VALUES (?1, 'gdrive', ?2, ?3)",
            params![gstate, auth.id.to_string(), Utc::now().to_rfc3339()],
        );
    }

    let redirect_uri = crate::gdrive::gdrive_redirect_uri(&state.public_base_url);
    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?response_type=code&client_id={}&redirect_uri={}&scope={}&access_type=offline&prompt=consent&state={}",
        urlencoding::encode(cfg.client_id.trim()),
        urlencoding::encode(&redirect_uri),
        urlencoding::encode("https://www.googleapis.com/auth/drive.file"),
        urlencoding::encode(&gstate),
    );
    Redirect::temporary(&url).into_response()
}

#[derive(Debug, Deserialize)]
pub struct GdriveCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

pub async fn admin_gdrive_callback_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<GdriveCallbackQuery>,
) -> Response {
    use axum::response::Redirect;
    use rusqlite::OptionalExtension;

    if let Some(err) = q.error {
        return Redirect::to(&format!(
            "/?admin_tab=settings&gdrive_error={}",
            urlencoding::encode(&err)
        ))
        .into_response();
    }

    let code = q.code.unwrap_or_default();
    let st = q.state.unwrap_or_default();
    if code.is_empty() || st.is_empty() {
        return Redirect::to("/?admin_tab=settings&gdrive_error=missing_code").into_response();
    }

    let gcfg = {
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => {
                return Redirect::to("/?admin_tab=settings&gdrive_error=db_error").into_response()
            }
        };
        let valid: Option<String> = conn
            .query_row(
                "SELECT code_verifier FROM oidc_states WHERE state = ?1",
                params![st],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        let _ = conn.execute("DELETE FROM oidc_states WHERE state = ?1", params![st]);
        if valid.as_deref() != Some("gdrive") {
            return Redirect::to("/?admin_tab=settings&gdrive_error=invalid_state").into_response();
        }
        crate::gdrive::load_storage_settings(&conn).gdrive
    };

    let redirect_uri = crate::gdrive::gdrive_redirect_uri(&state.public_base_url);
    let (access_token, refresh_token_opt) =
        match crate::gdrive::exchange_code_for_tokens(&gcfg, &code, &redirect_uri).await {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("Google Drive OAuth exchange failed: {e}");
                return Redirect::to("/?admin_tab=settings&gdrive_error=token_exchange_failed")
                    .into_response();
            }
        };

    let email = crate::gdrive::fetch_connected_email(&access_token)
        .await
        .unwrap_or_default();
    let folder_id = crate::gdrive::ensure_app_folder(&access_token, &gcfg.folder_id)
        .await
        .unwrap_or_else(|_| gcfg.folder_id.clone());
    let ip = extract_ip(&headers);

    if let Ok(conn) = state.db.lock() {
        let mut settings = crate::gdrive::load_storage_settings(&conn);
        if let Some(rt) = refresh_token_opt {
            settings.gdrive.refresh_token = rt;
        }
        settings.gdrive.connected_email = email.clone();
        settings.gdrive.folder_id = folder_id;
        settings.mode = "gdrive".to_string();
        let _ = crate::gdrive::save_storage_settings(&conn, &settings);

        log_activity(
            &conn,
            None,
            &email,
            "Super-Admin",
            "update_settings",
            Some("storage"),
            None,
            Some("Google Drive"),
            &format!("Google Drive connecté ({email})"),
            ip.as_deref(),
        );
    }

    Redirect::to("/?admin_tab=settings&gdrive=connected").into_response()
}

pub async fn admin_gdrive_test_handler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    let cfg = {
        let conn = state
            .db
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
        crate::gdrive::load_storage_settings(&conn).gdrive
    };

    let access_token = crate::gdrive::get_access_token(&cfg)
        .await
        .map_err(|e| api_error(StatusCode::BAD_GATEWAY, e))?;
    let folder_id = crate::gdrive::ensure_app_folder(&access_token, &cfg.folder_id)
        .await
        .map_err(|e| api_error(StatusCode::BAD_GATEWAY, e))?;
    let email = crate::gdrive::fetch_connected_email(&access_token)
        .await
        .unwrap_or_else(|| cfg.connected_email.clone());

    if let Ok(conn) = state.db.lock() {
        let mut settings = crate::gdrive::load_storage_settings(&conn);
        settings.gdrive.folder_id = folder_id.clone();
        if !email.is_empty() {
            settings.gdrive.connected_email = email.clone();
        }
        let _ = crate::gdrive::save_storage_settings(&conn, &settings);
    }

    Ok(Json(json!({
        "ok": true,
        "connected_email": email,
        "folder_id": folder_id,
    })))
}

pub async fn admin_gdrive_disconnect_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
) -> ApiResult {
    if !auth.is_super_admin() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Accès réservé au Super-Admin.",
        ));
    }

    let ip = extract_ip(&headers);
    let conn = state
        .db
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "DB lock error"))?;
    let mut settings = crate::gdrive::load_storage_settings(&conn);
    settings.mode = "local".to_string();
    settings.gdrive.refresh_token.clear();
    settings.gdrive.connected_email.clear();
    crate::gdrive::save_storage_settings(&conn, &settings)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    log_activity(
        &conn,
        Some(auth.id),
        &auth.email,
        &auth.display_name,
        "update_settings",
        Some("storage"),
        None,
        Some("Google Drive"),
        "Google Drive déconnecté (retour au stockage local VPS)",
        ip.as_deref(),
    );

    Ok(Json(json!({ "ok": true })))
}
