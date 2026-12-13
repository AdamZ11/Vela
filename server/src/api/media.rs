//! Fájlok kiszolgálása: a hangfájl az eredeti formájában (byte-range kérésekkel, így a
//! lejátszó tekerhet benne), és a borítók.

use axum::extract::{Path as UrlPath, Query, Request, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use tower::ServiceExt;
use tower_http::services::ServeFile;
use utoipa::IntoParams;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::covers::CoverStore;

/// A hangfájl MIME típusa a kiterjesztés alapján.
fn audio_mime(path: &str) -> &'static str {
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "aif" | "aiff" => "audio/aiff",
        "m4a" | "alac" => "audio/mp4",
        "mka" => "audio/x-matroska",
        "dsf" => "audio/x-dsf",
        "dff" => "audio/x-dff",
        _ => "application/octet-stream",
    }
}

async fn serve(path: impl AsRef<std::path::Path>, mime: &'static str, req: Request) -> ApiResult<Response> {
    let mut res = ServeFile::new(path).oneshot(req).await.map_err(ApiError::internal)?.into_response();
    if res.status().is_success() {
        res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    }
    Ok(res)
}

/// A szám eredeti fájlja, változtatás nélkül. Támogatja a `Range` fejlécet (tekerés).
#[utoipa::path(get, path = "/api/tracks/{id}/stream", tag = "Lejátszás",
    params(("id" = i64, Path, description = "A szám azonosítója")),
    responses(
        (status = 200, description = "A teljes fájl", content_type = "application/octet-stream"),
        (status = 206, description = "A kért bájttartomány"),
        (status = 404, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn stream(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, req: Request) -> ApiResult<Response> {
    let path = sqlx::query_scalar!("SELECT path FROM tracks WHERE id = $1", id)
        .fetch_optional(&s.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("szám"))?;
    if !std::path::Path::new(&path).is_file() {
        return Err(ApiError::new(axum::http::StatusCode::GONE, "file_missing", "A fájl már nincs meg a szerveren; szkennelés után eltűnik a zenetárból."));
    }
    serve(&path, audio_mime(&path), req).await
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CoverQuery {
    /// A kívánt méret (px, a hosszabbik oldal): 128, 256, 512 vagy 1024-re kerekítve felfelé.
    /// Ha nincs megadva, az eredeti kép.
    pub size: Option<u32>,
}

/// Borítókép. Az azonosító a kép tartalmából készül, ezért a válasz korlátlanul
/// gyorsítótárazható. Nem kell hozzá token (az azonosító nem kitalálható).
#[utoipa::path(get, path = "/api/covers/{id}", tag = "Lejátszás",
    params(("id" = String, Path, description = "A borító azonosítója (az albumoknál `cover`)"), CoverQuery),
    responses(
        (status = 200, description = "JPEG vagy PNG kép", content_type = "image/jpeg"),
        (status = 404, body = ErrorBody)))]
pub async fn cover(State(s): State<AppState>, UrlPath(id): UrlPath<String>, Query(q): Query<CoverQuery>, req: Request) -> ApiResult<Response> {
    if !CoverStore::is_valid_id(&id) {
        return Err(ApiError::not_found("borító"));
    }
    let store = s.covers.clone();
    let found = match q.size {
        None => store.original(&id),
        Some(size) => tokio::task::spawn_blocking(move || store.thumbnail(&id, size.max(1))).await??,
    };
    let (path, mime) = found.ok_or_else(|| ApiError::not_found("borító"))?;
    let mut res = serve(path, mime, req).await?;
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    Ok(res)
}

#[cfg(test)]
mod tests {
    #[test]
    fn mime_by_extension() {
        assert_eq!(super::audio_mime("/zene/a.FLAC"), "audio/flac");
        assert_eq!(super::audio_mime("/zene/a.dsf"), "audio/x-dsf");
        assert_eq!(super::audio_mime("/zene/a"), "application/octet-stream");
    }
}
