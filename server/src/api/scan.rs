//! A szkennelés indítása, állapota, leállítása.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use chrono::{Local, TimeZone, Utc};

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::scan::{ScanStatus, ScanSummary, StartError, next_daily_run};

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

/// A szkennelés állapota: a futó szkennelés, az utolsó befejezett, és a napi ütemezés.
#[utoipa::path(get, path = "/api/scan", tag = "Szkennelés",
    responses((status = 200, body = ScanStatus)), security(("token" = []), ("cookie" = [])))]
pub async fn status(State(s): State<AppState>) -> ApiResult<Json<ScanStatus>> {
    let mut status = s.scanner.status();
    if status.last.is_none() {
        // A szerver újraindulása után az adatbázisból.
        status.last = sqlx::query!(
            "SELECT id, status, files_seen, files_read, files_failed, started_at, finished_at AS \"finished_at!\", error
             FROM scans WHERE finished_at IS NOT NULL ORDER BY id DESC LIMIT 1"
        )
        .fetch_optional(&s.pool)
        .await?
        .map(|r| ScanSummary {
            id: r.id,
            status: r.status,
            files_seen: u64::try_from(r.files_seen).unwrap_or(0),
            files_read: u64::try_from(r.files_read).unwrap_or(0),
            files_failed: u64::try_from(r.files_failed).unwrap_or(0),
            started_at: r.started_at,
            finished_at: r.finished_at,
            error: r.error,
        });
    }
    if let Some(at) = s.scan_at {
        status.daily_at = Some(at.format("%H:%M").to_string());
        let next = next_daily_run(at, Local::now().naive_local());
        status.next_run_at = Local.from_local_datetime(&next).earliest().map(|t| t.with_timezone(&Utc));
    }
    Ok(Json(status))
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
