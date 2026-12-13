//! A szkennelés indítása, állapota, leállítása.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::scan::{ScanStatus, StartError};

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StartScan {
    /// Csak ezt a mappát; alapból mindet.
    pub folder_id: Option<i64>,
    /// A változatlan mappákat is újraolvassa (pl. ha a szerver új adatot gyűjt).
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScanStarted {
    pub id: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScanStopped {
    /// Futott-e szkennelés.
    pub stopped: bool,
}

/// A szkennelés állapota.
#[utoipa::path(get, path = "/api/scan", tag = "Szkennelés",
    responses((status = 200, body = ScanStatus)), security(("token" = []), ("cookie" = [])))]
pub async fn status(State(s): State<AppState>) -> Json<ScanStatus> {
    Json(s.scanner.status())
}

/// Szkennelés indítása a háttérben. A törzs elhagyható.
#[utoipa::path(post, path = "/api/scan", tag = "Szkennelés", request_body(content = Option<StartScan>),
    responses(
        (status = 202, body = ScanStarted),
        (status = 404, body = ErrorBody, description = "Nincs ilyen mappa"),
        (status = 409, body = ErrorBody, description = "Már fut egy szkennelés")),
    security(("token" = []), ("cookie" = [])))]
pub async fn start(State(s): State<AppState>, body: Option<Json<StartScan>>) -> ApiResult<(StatusCode, Json<ScanStarted>)> {
    let body = body.map(|Json(b)| b).unwrap_or_default();
    match s.scanner.start(body.folder_id, body.force).await {
        Ok(id) => Ok((StatusCode::ACCEPTED, Json(ScanStarted { id }))),
        Err(StartError::AlreadyRunning) => Err(ApiError::conflict("scan_running", "Már fut egy szkennelés.")),
        Err(StartError::UnknownFolder) => Err(ApiError::not_found("figyelt mappa")),
        Err(StartError::Db(e)) => Err(e.into()),
    }
}

/// A futó szkennelés leállítása. Ami addig elkészült, megmarad; törlés nem történik.
#[utoipa::path(post, path = "/api/scan/stop", tag = "Szkennelés",
    responses((status = 200, body = ScanStopped)), security(("token" = []), ("cookie" = [])))]
pub async fn stop(State(s): State<AppState>) -> Json<ScanStopped> {
    Json(ScanStopped { stopped: s.scanner.stop() })
}
