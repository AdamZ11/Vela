//! Fájlok kiszolgálása: a hangfájl az eredeti formájában (byte-range kérésekkel, így a
//! lejátszó tekerhet benne) vagy átkódolva, és a borítók.

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures::StreamExt;
use serde::Deserialize;
use tokio_util::io::ReaderStream;
use tower::ServiceExt;
use tower_http::services::ServeFile;
use utoipa::IntoParams;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::covers::CoverStore;
use crate::transcode::{Profile, Source};

/// A hangfájl MIME típusa a kiterjesztés alapján.
pub(crate) fn audio_mime(path: &str) -> &'static str {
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

pub(crate) async fn serve(path: impl AsRef<std::path::Path>, mime: &'static str, req: Request) -> ApiResult<Response> {
    let mut res = ServeFile::new(path).oneshot(req).await.map_err(ApiError::internal)?.into_response();
    if res.status().is_success() {
        res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    }
    Ok(res)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StreamQuery {
    /// `original` (alapból): az eredeti fájl; `flac`: legfeljebb 16 bit / 48 kHz; `opus256`,
    /// `opus128`: Opus Ogg-ban. A DSD az átkódolt formátumokban PCM-re alakul.
    pub format: Option<String>,
    /// Átkódolásnál innen kezdi (ms); az eredeti fájlban a `Range` fejléccel lehet tekerni.
    pub start: Option<u64>,
}

/// A szám hangja. Alapból az eredeti fájl, változtatás nélkül, `Range` támogatással (tekerés).
/// A `format` paraméterrel átkódolva jön (mobilnethez): ilyenkor nincs `Range`, a tekerés a
/// `start` paraméterrel megy, és az `X-Vela-Format` fejléc mondja meg a kimenet formátumát, az
/// `X-Vela-Duration-Ms` pedig a hátralévő hosszt (a folyamból ez előre nem derül ki).
#[utoipa::path(get, path = "/api/tracks/{id}/stream", tag = "Lejátszás",
    params(("id" = i64, Path, description = "A szám azonosítója"), StreamQuery),
    responses(
        (status = 200, description = "A teljes fájl, vagy az átkódolt hang", content_type = "application/octet-stream"),
        (status = 206, description = "A kért bájttartomány"),
        (status = 400, body = ErrorBody, description = "Ismeretlen formátum"),
        (status = 404, body = ErrorBody),
        (status = 410, body = ErrorBody, description = "A fájl már nincs meg"),
        (status = 503, body = ErrorBody, description = "Az átkódolás nem érhető el, vagy épp foglalt")),
    security(("token" = []), ("cookie" = [])))]
pub async fn stream(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, Query(q): Query<StreamQuery>, req: Request) -> ApiResult<Response> {
    let t = sqlx::query!("SELECT path, sample_rate, bits, channels, dsd FROM tracks WHERE id = $1", id)
        .fetch_optional(&s.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("szám"))?;
    if !std::path::Path::new(&t.path).is_file() {
        return Err(ApiError::new(StatusCode::GONE, "file_missing", "A fájl már nincs meg a szerveren; szkennelés után eltűnik a zenetárból."));
    }
    // A zeneelemzés lejátszás közben alapból szünetel.
    s.analyzer.playback();
    let format = q.format.as_deref().map(str::trim).filter(|f| !f.is_empty() && !f.eq_ignore_ascii_case("original"));
    let Some(format) = format else {
        return serve(&t.path, audio_mime(&t.path), req).await;
    };
    let profile = Profile::parse(format)
        .ok_or_else(|| ApiError::bad_request("unknown_format", format!("Ismeretlen formátum: „{format}” (original, flac, opus256, opus128).")))?;
    let transcoder = s
        .transcoder
        .as_ref()
        .filter(|tr| tr.supports(profile))
        .ok_or_else(|| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "transcoding_unavailable", "Az átkódolás nem érhető el ezen a szerveren (nincs megfelelő ffmpeg)."))?;
    let src = Source {
        sample_rate: u32::try_from(t.sample_rate).unwrap_or(0),
        bits: t.bits.and_then(|b| u32::try_from(b).ok()),
        channels: u32::try_from(t.channels).unwrap_or(2),
        dsd: t.dsd,
    };
    let start = q.start.unwrap_or(0);
    let duration_ms: i64 = sqlx::query_scalar("SELECT duration_ms FROM tracks WHERE id = $1").bind(id).fetch_one(&s.pool).await?;
    let left = u64::try_from(duration_ms).unwrap_or(0).saturating_sub(start);
    let running = transcoder
        .start(profile, src, std::path::Path::new(&t.path), start)
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "transcoding_busy", "Most túl sok átkódolás fut egyszerre; próbáld újra kicsit később."))?;
    let label = running.output.label(profile);
    let rate = running.output.sample_rate.to_string();
    let permit = running.permit;
    // A hely addig foglalt, amíg a kliens olvassa a streamet.
    let body = Body::from_stream(ReaderStream::new(running.stdout).map(move |chunk| {
        let _ = &permit;
        chunk
    }));
    let mut res = Response::new(body);
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(profile.mime()));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("none"));
    h.insert("x-vela-format", HeaderValue::from_str(&label).map_err(ApiError::internal)?);
    h.insert("x-vela-sample-rate", HeaderValue::from_str(&rate).map_err(ApiError::internal)?);
    h.insert("x-vela-duration-ms", HeaderValue::from(left));
    Ok(res)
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

/// Egy szám hullámformája az idősávhoz.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct Waveform {
    /// A sávok magassága (0–255) egyenletesen a szám hosszán: a szakasz hangereje.
    pub peaks: Vec<u8>,
}

/// A szám hullámformája ([`crate::waveform::BARS`] sáv).
///
/// Első kéréskor a szerver kiszámolja (ffmpeg), utána megjegyzi. 503 `waveform_unavailable`, ha a
/// szerveren nincs ffmpeg: ilyenkor az appok sima idősávot mutatnak.
#[utoipa::path(get, path = "/api/tracks/{id}/waveform", tag = "Zenetár",
    params(("id" = i64, Path, description = "A szám azonosítója")),
    responses((status = 200, body = Waveform), (status = 404, body = ErrorBody, description = "Nincs ilyen szám"),
        (status = 503, body = ErrorBody, description = "Nincs ffmpeg a szerveren (`waveform_unavailable`)")),
    security(("token" = []), ("cookie" = [])))]
pub async fn waveform(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<Response> {
    if !s.waveforms.available() {
        return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "waveform_unavailable", "A hullámforma nem érhető el ezen a szerveren (nincs ffmpeg)."));
    }
    let path: String = sqlx::query_scalar("SELECT path FROM tracks WHERE id = $1")
        .bind(id)
        .fetch_optional(&s.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("szám"))?;
    let peaks = s.waveforms.get(id, std::path::Path::new(&path)).await.map_err(ApiError::internal)?;
    let mut res = axum::Json(Waveform { peaks }).into_response();
    // A hullámforma csak a fájllal változik: a kliens egy napig tarthatja.
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=86400"));
    Ok(res)
}
