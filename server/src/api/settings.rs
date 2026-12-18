//! A szerver beállításai (admin).

use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use utoipa::ToSchema;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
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
    pub online_artist_info: Option<bool>,
    pub analysis_paused: Option<bool>,
    pub analysis_night_only: Option<bool>,
    pub analysis_during_playback: Option<bool>,
    #[schema(maximum = 100)]
    pub recommend_discovery: Option<u8>,
    #[schema(maximum = 100)]
    pub recommend_strictness: Option<u8>,
    #[schema(maximum = 100)]
    pub recommend_artist_spacing: Option<u8>,
    pub automix_tempo_match: Option<bool>,
    pub automix_key_match: Option<bool>,
    pub automix_skip_albums: Option<bool>,
    pub connect_enabled: Option<bool>,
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
    for (value, field) in [
        (patch.online_artist_info, &mut current.online_artist_info),
        (patch.automix_tempo_match, &mut current.automix_tempo_match),
        (patch.automix_key_match, &mut current.automix_key_match),
        (patch.automix_skip_albums, &mut current.automix_skip_albums),
        (patch.connect_enabled, &mut current.connect_enabled),
    ] {
        if let Some(v) = value {
            *field = v;
        }
    }
    for (value, field) in [
        (patch.recommend_discovery, &mut current.recommend_discovery),
        (patch.recommend_strictness, &mut current.recommend_strictness),
        (patch.recommend_artist_spacing, &mut current.recommend_artist_spacing),
    ] {
        if let Some(v) = value {
            if v > 100 {
                return Err(ApiError::bad_request("invalid_setting", "Az ajánló csúszkái 0 és 100 közötti értéket kapnak."));
            }
            *field = v;
        }
    }
    settings::save(&s.pool, &current).await?;
    if !current.connect_enabled {
        s.connect.close_all();
    }
    Ok(Json(current))
}
