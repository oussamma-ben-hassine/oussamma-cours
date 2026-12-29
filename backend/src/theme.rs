use axum::{extract::State, http::StatusCode, Json};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;

use crate::{db::AppState, models::DesignConfig};

#[derive(Debug, Deserialize)]
struct ParentBootstrapPartial {
    design: DesignConfig,
}

pub async fn resolve_active_design(state: &AppState) -> DesignConfig {
    let now_ts = Utc::now().timestamp();
    {
        let guard = state.cached_design.read().await;
        if now_ts - guard.1 < 60 && guard.1 > 0 {
            return guard.0.clone();
        }
    }

    let url = format!("{}/api/bootstrap", state.oussamma_base_url.trim_end_matches('/'));
    if let Ok(cli) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
    {
        if let Ok(resp) = cli.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(parsed) = resp.json::<ParentBootstrapPartial>().await {
                    let mut guard = state.cached_design.write().await;
                    *guard = (parsed.design.clone(), now_ts);
                    return parsed.design;
                }
            }
        }
    }

    let mut guard = state.cached_design.write().await;
    guard.1 = now_ts;
    guard.0.clone()
}

pub async fn bootstrap_handler(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let design = resolve_active_design(&state).await;
    Ok(Json(json!({
        "app_name": "Oussama Cours",
        "oussamma_base_url": state.oussamma_base_url,
        "design": design,
        "allow_registration": state.allow_registration,
        "sso_enabled": state.sso_configured(),
        "max_upload_mb": state.max_upload_bytes / (1024 * 1024),
    })))
}
