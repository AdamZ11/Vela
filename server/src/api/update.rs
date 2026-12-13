//! A szerver frissítése (admin): a futó és a legújabb verzió, a kiadási jegyzet, és a frissítés
//! indítása ([`crate::update`]).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::update::UpdateInfo;

/// A futó és a legújabb verzió, a jegyzet, a frissítés módja és állapota (a legújabb kiadást
/// legfeljebb óránként nézi meg a GitHubon).
#[utoipa::path(get, path = "/api/update", tag = "Szerver",
    responses((status = 200, body = UpdateInfo), (status = 403, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn update_status(State(s): State<AppState>) -> Json<UpdateInfo> {
    Json(s.updater.info().await)
}

/// A legújabb kiadás megnézése most (a gyorsítótár nélkül).
#[utoipa::path(post, path = "/api/update/check", tag = "Szerver",
    responses((status = 200, body = UpdateInfo), (status = 403, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn check_update(State(s): State<AppState>) -> Json<UpdateInfo> {
    // A hiba az `checkError` mezőbe kerül.
    let _ = s.updater.check(true).await;
    Json(s.updater.info().await)
}

/// A frissítés indítása a legújabb verzióra. A munka a háttérben fut (letöltés, ellenőrzés,
/// csere); a végén a szerver újraindul, ezért a felület a `/api/health` verzióját figyeli.
#[utoipa::path(post, path = "/api/update", tag = "Szerver",
    responses((status = 202, body = UpdateInfo), (status = 409, body = ErrorBody, description = "Nincs újabb verzió, már fut egy frissítés, vagy itt nem lehet frissíteni"), (status = 403, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn start_update(State(s): State<AppState>) -> ApiResult<(StatusCode, Json<UpdateInfo>)> {
    s.updater.start().map_err(|e| ApiError::conflict("update_unavailable", e))?;
    Ok((StatusCode::ACCEPTED, Json(s.updater.info().await)))
}
