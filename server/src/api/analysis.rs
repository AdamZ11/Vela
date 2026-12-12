//! Zeneelemzés: az admin állapotoldala, és az elemző konténer végpontjai (munka kérése, a
//! hangfájl letöltése, az eredmény visszaküldése).

use axum::Json;
use axum::extract::{Path as UrlPath, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use super::media;
use crate::analysis::{self, AnalysisStatus, Job, LibraryMap, ModelResult, SignalResult, Wait, WorkerVersion};
use crate::settings;

/// Az elemző végpontjai: csak az elemző tokenjével (`Authorization: Bearer …`).
pub async fn require_analyzer(State(s): State<AppState>, req: Request, next: Next) -> Result<Response, ApiError> {
    let token = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    if !token.is_some_and(|t| s.analyzer.check(t)) {
        return Err(ApiError::unauthorized());
    }
    Ok(next.run(req).await)
}

async fn current_status(s: &AppState) -> ApiResult<AnalysisStatus> {
    let settings = settings::load(&s.pool).await?;
    Ok(analysis::status(&s.pool, &s.analyzer, &settings, Utc::now(), Local::now().time()).await?)
}

/// A zeneelemzés állása: szakaszonként, jellemzőnként, a becsült hátralévő idővel és az elérhető
/// elemzőkkel.
#[utoipa::path(get, path = "/api/analysis", tag = "Zeneelemzés",
    responses((status = 200, body = AnalysisStatus), (status = 403, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn analysis_status(State(s): State<AppState>) -> ApiResult<Json<AnalysisStatus>> {
    Ok(Json(current_status(&s).await?))
}

/// Teljes újraelemzés: minden szám újra sorra kerül. A régi eredmények addig használhatók.
#[utoipa::path(post, path = "/api/analysis/reanalyze", tag = "Zeneelemzés",
    responses((status = 200, body = AnalysisStatus), (status = 403, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn reanalyze(State(s): State<AppState>) -> ApiResult<Json<AnalysisStatus>> {
    let n = analysis::reanalyze(&s.pool).await?;
    tracing::info!(tracks = n, "teljes újraelemzés");
    Ok(Json(current_status(&s).await?))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MapQuery {
    /// Legfeljebb ennyi pont (alapból 1500, legfeljebb 5000).
    pub limit: Option<i64>,
}

/// A zenetár térképe: vízszintesen az energia, függőlegesen a hangulat.
#[utoipa::path(get, path = "/api/analysis/map", tag = "Zeneelemzés", params(MapQuery),
    responses((status = 200, body = LibraryMap), (status = 403, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn library_map(State(s): State<AppState>, Query(q): Query<MapQuery>) -> ApiResult<Json<LibraryMap>> {
    Ok(Json(analysis::library_map(&s.pool, q.limit.unwrap_or(1500).clamp(1, 5000)).await?))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaimRequest {
    /// Az elemző neve (pl. a konténer gépneve).
    pub worker: String,
    pub version: WorkerVersion,
    /// Párhuzamosan elemzett számok.
    pub threads: u32,
    /// Legfeljebb ennyi munkát kér (1–32).
    pub max: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaimResponse {
    pub jobs: Vec<Job>,
    /// Ha nincs munka: ennyi másodperc múlva jelentkezzen újra.
    pub retry_after: Option<u64>,
    /// Ha most nem kaphat munkát, vagy csak lassabban: miért.
    pub waiting: Option<Wait>,
    /// Ha meg van adva: egyszerre legfeljebb ennyi elemzés fusson (lejátszás közben 1).
    pub limit: Option<u32>,
}

/// Munka kérése (az elemzőnek). Ha most nem kaphat (szünet, csak éjszaka, vagy minden kész), üres
/// listát kap, és hogy mikor jelentkezzen újra. Lejátszás közben egyszerre csak egy számot kap.
#[utoipa::path(post, path = "/api/analyzer/claim", tag = "Elemző", request_body = ClaimRequest,
    responses((status = 200, body = ClaimResponse), (status = 400, body = ErrorBody), (status = 401, body = ErrorBody)),
    security(("analyzer" = [])))]
pub async fn claim(State(s): State<AppState>, Json(req): Json<ClaimRequest>) -> ApiResult<Json<ClaimResponse>> {
    let name = req.worker.trim();
    if name.is_empty() || name.len() > 100 || req.version.signal < 1 || req.version.model < 1 {
        return Err(ApiError::bad_request("invalid_claim", "Az elemző neve és a szakaszok verziója (≥ 1) kötelező."));
    }
    let settings = settings::load(&s.pool).await?;
    let now = Utc::now();
    let waiting = s.analyzer.wait(&settings, Local::now().time());
    let slowed = waiting.is_none() && s.analyzer.slowed(&settings, now);
    s.analyzer.seen(name, &req.version, req.threads, waiting.map(|w| w.0).or(slowed.then_some(Wait::Playback)));
    if let Some((wait, retry)) = waiting {
        return Ok(Json(ClaimResponse { jobs: Vec::new(), retry_after: Some(retry), waiting: Some(wait), limit: None }));
    }
    let max = if slowed { 1 } else { req.max.clamp(1, 32) };
    let jobs = analysis::claim(&s.pool, name, &req.version, max).await?;
    let retry_after = jobs.is_empty().then_some(120);
    Ok(Json(ClaimResponse { jobs, retry_after, waiting: slowed.then_some(Wait::Playback), limit: slowed.then_some(1) }))
}

/// A szám hangfájlja az eredeti formájában (`Range` támogatással), az elemzőnek.
#[utoipa::path(get, path = "/api/analyzer/tracks/{id}/file", tag = "Elemző", params(("id" = i64, Path)),
    responses((status = 200, description = "A fájl", content_type = "application/octet-stream"), (status = 206, description = "A kért bájttartomány"),
        (status = 401, body = ErrorBody), (status = 404, body = ErrorBody), (status = 410, body = ErrorBody)),
    security(("analyzer" = [])))]
pub async fn track_file(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, req: Request) -> ApiResult<Response> {
    let path = sqlx::query_scalar!("SELECT path FROM tracks WHERE id = $1", id).fetch_optional(&s.pool).await?.ok_or_else(|| ApiError::not_found("szám"))?;
    if !std::path::Path::new(&path).is_file() {
        return Err(ApiError::new(StatusCode::GONE, "file_missing", "A fájl már nincs meg a szerveren."));
    }
    media::serve(&path, media::audio_mime(&path), req).await
}

/// A jelfeldolgozás eredménye (tempó, ütemek, hangnem, hangosság, intro és outro).
#[utoipa::path(put, path = "/api/analyzer/tracks/{id}/signal", tag = "Elemző", params(("id" = i64, Path)), request_body = SignalResult,
    responses((status = 204), (status = 400, body = ErrorBody), (status = 401, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("analyzer" = [])))]
pub async fn submit_signal(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, Json(r): Json<SignalResult>) -> ApiResult<StatusCode> {
    if let Some(problem) = analysis::check_signal(&r) {
        return Err(ApiError::bad_request("invalid_result", format!("Hibás eredmény: {problem}.")));
    }
    if !analysis::save_signal(&s.pool, id, &r).await? {
        return Err(ApiError::not_found("szám"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A gépi tanulás eredménye (energia, hangulat, műfaj, hasonlósági ujjlenyomat). 409: a fájl
/// azóta megváltozott, az eredmény elavult.
#[utoipa::path(put, path = "/api/analyzer/tracks/{id}/model", tag = "Elemző", params(("id" = i64, Path)), request_body = ModelResult,
    responses((status = 204), (status = 400, body = ErrorBody), (status = 401, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("analyzer" = [])))]
pub async fn submit_model(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, Json(r): Json<ModelResult>) -> ApiResult<StatusCode> {
    if let Some(problem) = analysis::check_model(&r) {
        return Err(ApiError::bad_request("invalid_result", format!("Hibás eredmény: {problem}.")));
    }
    if !analysis::save_model(&s.pool, id, &r).await? {
        return Err(ApiError::conflict("stale_result", "A szám vagy a fájl azóta megváltozott; újra sorra kerül."));
    }
    Ok(StatusCode::NO_CONTENT)
}
