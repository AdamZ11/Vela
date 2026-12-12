//! Automix: az átmenetek a lejátszási sorhoz (lásd [`crate::automix`]).

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::automix::{self, DEFAULT_LENGTH, MAX_LENGTH, MIN_LENGTH, Options, Transition};
use crate::settings;

/// Legfeljebb ennyi szám egy kérésben.
const MAX_TRACKS: usize = 200;

/// A sor (vagy a következő része) a lejátszás sorrendjében.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanRequest {
    pub tracks: Vec<i64>,
    /// Az átmenet hossza másodpercben (2–16, alapból 8); egész ütemekre kerekül.
    pub length: Option<f64>,
}

/// Az átmenetek a sor egymást követő számai között, és a szerver Automix-beállításai.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub tempo_match: bool,
    pub key_match: bool,
    pub skip_albums: bool,
    pub length: f64,
    /// Minden szomszédos párhoz egy (az ismeretlen számok kimaradnak).
    pub transitions: Vec<Transition>,
}

/// Átmenetek a lejátszási sorhoz: hol kezdődjön, meddig tartson, kell-e tempóillesztés, vagy
/// marad a hézagmentes váltás (album, DSD, eltérő mintavétel).
#[utoipa::path(post, path = "/api/automix/plan", tag = "Automix", operation_id = "automix_plan", request_body = PlanRequest,
    responses((status = 200, body = Plan), (status = 400, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn plan(State(s): State<AppState>, Json(req): Json<PlanRequest>) -> ApiResult<Json<Plan>> {
    let length = req.length.unwrap_or(DEFAULT_LENGTH);
    if !length.is_finite() || !(MIN_LENGTH..=MAX_LENGTH).contains(&length) {
        return Err(ApiError::bad_request("invalid_length", "Az átmenet 2 és 16 másodperc közötti lehet."));
    }
    if req.tracks.len() > MAX_TRACKS {
        return Err(ApiError::bad_request("too_many_tracks", "Egyszerre legfeljebb 200 szám kérhető."));
    }
    let settings = settings::load(&s.pool).await?;
    let options = Options {
        length,
        tempo_match: settings.automix_tempo_match,
        key_match: settings.automix_key_match,
        skip_albums: settings.automix_skip_albums,
    };
    let facts: HashMap<i64, automix::TrackFacts> =
        automix::facts(&s.pool, &req.tracks).await?.into_iter().map(|f| (f.id, f)).collect();
    let transitions = req
        .tracks
        .windows(2)
        .filter_map(|w| Some(automix::plan(facts.get(&w[0])?, facts.get(&w[1])?, &options)))
        .collect();
    Ok(Json(Plan {
        tempo_match: options.tempo_match,
        key_match: options.key_match,
        skip_albums: options.skip_albums,
        length,
        transitions,
    }))
}
