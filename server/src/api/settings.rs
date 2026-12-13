//! A szerver beállításai (admin).

use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use utoipa::ToSchema;

use super::AppState;
use super::error::{ApiResult, ErrorBody};
use crate::settings::{self, Settings};

/// A szerver beállításai.
#[utoipa::path(get, path = "/api/settings", tag = "Szerver",
    responses((status = 200, body = Settings), (status = 403, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn get_settings(State(s): State<AppState>) -> ApiResult<Json<Settings>> {
    Ok(Json(settings::load(&s.pool).await?))
}

/// A módosítandó beállítások; ami hiányzik, az marad.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub online_lyrics: Option<bool>,
    pub online_metadata: Option<bool>,
    pub analysis_paused: Option<bool>,
    pub analysis_night_only: Option<bool>,
    pub analysis_during_playback: Option<bool>,
}

/// Beállítások módosítása; a válasz az új állapot.
#[utoipa::path(patch, path = "/api/settings", tag = "Szerver", request_body = SettingsPatch,
    responses((status = 200, body = Settings), (status = 403, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn update_settings(State(s): State<AppState>, Json(patch): Json<SettingsPatch>) -> ApiResult<Json<Settings>> {
    let mut current = settings::load(&s.pool).await?;
    if let Some(v) = patch.online_lyrics {
        current.online_lyrics = v;
    }
    if let Some(v) = patch.online_metadata {
        current.online_metadata = v;
    }
    if let Some(v) = patch.analysis_paused {
        current.analysis_paused = v;
    }
    if let Some(v) = patch.analysis_night_only {
        current.analysis_night_only = v;
    }
    if let Some(v) = patch.analysis_during_playback {
        current.analysis_during_playback = v;
    }
    settings::save(&s.pool, &current).await?;
    Ok(Json(current))
}
