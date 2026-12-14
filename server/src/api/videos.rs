//! Videoklipek és koncertfelvételek: lista, részletek a fejezetekkel, a videófájl és a kivont
//! hangsáv (`Range`-dzsel); a kezelés (mappák, szkennelés, fejezetek) csak adminnak.

use std::path::Path;

use axum::Json;
use axum::extract::{Path as UrlPath, Query, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use sqlx::postgres::PgRow;
use utoipa::{IntoParams, ToSchema};

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use super::media::serve;
use crate::video::VideoScanStatus;
use crate::video::chapters::Span;

/// Egy videó a listában.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    pub id: i64,
    pub title: String,
    pub artist: Option<String>,
    /// A zenetár előadója, ha van ilyen nevű.
    pub artist_id: Option<i64>,
    pub year: Option<i32>,
    /// `klip` vagy `koncert`.
    pub kind: String,
    pub duration_ms: i64,
    pub container: String,
    pub video_codec: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub fps: Option<f64>,
    /// `hdr10`, `hlg`, `dolby-vision`; nincs = SDR.
    pub hdr: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_rate: Option<i32>,
    pub audio_bits: Option<i32>,
    pub audio_channels: Option<i32>,
    /// A poszter azonosítója (`/api/covers/{id}`).
    pub poster: Option<String>,
    /// A hangsáv lejátszható (`/api/videos/{id}/audio`).
    pub audio_ready: bool,
    pub file_size: i64,
    pub chapter_count: i64,
}

/// Egy fejezet (koncertnél egy szám).
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub start_ms: i64,
    pub end_ms: i64,
    pub title: String,
    /// A zenetár száma, ha megvan (csak olvasáskor).
    #[serde(default, skip_deserializing)]
    pub track_id: Option<i64>,
    /// A zenetárbeli szám minőségi osztálya (`cd`, `hires`, `dsd`…; csak olvasáskor).
    #[serde(default, skip_deserializing)]
    pub track_quality: Option<String>,
    /// A zenetárbeli szám formátuma (`FLAC 24/96`; csak olvasáskor).
    #[serde(default, skip_deserializing)]
    pub track_format: Option<String>,
}

/// Egy videó a fejezeteivel.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VideoDetails {
    #[serde(flatten)]
    pub video: Video,
    pub path: String,
    /// `varakozik`, `kesz` vagy `hiba`.
    pub audio_state: String,
    pub audio_error: Option<String>,
    /// Honnan vannak a fejezetek: `fajl`, `musicbrainz`, `kezi`.
    pub chapters_source: Option<String>,
    /// Miért nincsenek fejezetek.
    pub chapters_error: Option<String>,
    pub chapters: Vec<Chapter>,
}

const COLUMNS: &str = "v.id, v.title, v.artist, v.artist_id, v.year, v.kind, v.duration_ms, v.container, v.video_codec, v.width, v.height,
    v.fps, v.hdr, v.audio_codec, v.audio_rate, v.audio_bits, v.audio_channels, v.poster, v.audio_state, v.file_size,
    (SELECT count(*) FROM video_chapters c WHERE c.video_id = v.id) AS chapter_count";

fn video(r: &PgRow) -> Video {
    Video {
        id: r.get("id"),
        title: r.get("title"),
        artist: r.get("artist"),
        artist_id: r.get("artist_id"),
        year: r.get("year"),
        kind: r.get("kind"),
        duration_ms: r.get("duration_ms"),
        container: r.get("container"),
        video_codec: r.get("video_codec"),
        width: r.get("width"),
        height: r.get("height"),
        fps: r.get("fps"),
        hdr: r.get("hdr"),
        audio_codec: r.get("audio_codec"),
        audio_rate: r.get("audio_rate"),
        audio_bits: r.get("audio_bits"),
        audio_channels: r.get("audio_channels"),
        poster: r.get("poster"),
        audio_ready: r.get::<String, _>("audio_state") == "kesz",
        file_size: r.get("file_size"),
        chapter_count: r.get("chapter_count"),
    }
}

/// A videók, előadó és év szerint.
#[utoipa::path(get, path = "/api/videos", tag = "Videók", operation_id = "list_videos",
    responses((status = 200, body = Vec<Video>)), security(("token" = []), ("cookie" = [])))]
pub async fn list(State(s): State<AppState>) -> ApiResult<Json<Vec<Video>>> {
    let rows = sqlx::query(&format!("SELECT {COLUMNS} FROM videos v ORDER BY lower(coalesce(v.artist, '')), v.year NULLS LAST, lower(v.title)"))
        .fetch_all(&s.pool)
        .await?;
    Ok(Json(rows.iter().map(video).collect()))
}

async fn details(s: &AppState, id: i64) -> ApiResult<VideoDetails> {
    let r = sqlx::query(&format!("SELECT {COLUMNS}, v.path, v.audio_state, v.audio_error, v.chapters_source, v.chapters_error FROM videos v WHERE v.id = $1"))
        .bind(id)
        .fetch_optional(&s.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("videó"))?;
    let chapters = sqlx::query(
        "SELECT c.start_ms, c.end_ms, c.title, c.track_id, t.quality, t.codec, t.sample_rate, t.bits, t.dsd FROM video_chapters c
         LEFT JOIN tracks t ON t.id = c.track_id WHERE c.video_id = $1 ORDER BY c.idx",
    )
        .bind(id)
        .fetch_all(&s.pool)
        .await?
        .iter()
        .map(|c| Chapter {
            start_ms: c.get("start_ms"),
            end_ms: c.get("end_ms"),
            title: c.get("title"),
            track_id: c.get("track_id"),
            track_quality: c.get("quality"),
            track_format: c.get::<Option<String>, _>("codec").map(|codec| super::library::label(&codec, c.get("sample_rate"), c.get("bits"), c.get("dsd"))),
        })
        .collect();
    Ok(VideoDetails {
        video: video(&r),
        path: r.get("path"),
        audio_state: r.get("audio_state"),
        audio_error: r.get("audio_error"),
        chapters_source: r.get("chapters_source"),
        chapters_error: r.get("chapters_error"),
        chapters,
    })
}

/// Egy videó a fejezeteivel (koncertnél: melyik szám mikor szól).
#[utoipa::path(get, path = "/api/videos/{id}", tag = "Videók",
    params(("id" = i64, Path, description = "A videó azonosítója")),
    responses((status = 200, body = VideoDetails), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn get_video(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<Json<VideoDetails>> {
    Ok(Json(details(&s, id).await?))
}

fn video_mime(path: &str) -> &'static str {
    match Path::new(path).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("mp4" | "m4v") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("ts" | "m2ts") => "video/mp2t",
        Some("avi") => "video/x-msvideo",
        Some("mpg") => "video/mpeg",
        _ => "video/x-matroska",
    }
}

/// A videófájl, változatlanul (`Range`-dzsel: tekerés, letöltés). A hangot a kliens a
/// `/audio` végpontról játssza (a hangmotorral), a videó saját hangját némítja.
#[utoipa::path(get, path = "/api/videos/{id}/file", tag = "Videók",
    params(("id" = i64, Path, description = "A videó azonosítója")),
    responses(
        (status = 200, description = "A teljes fájl", content_type = "application/octet-stream"),
        (status = 206, description = "A kért bájttartomány"),
        (status = 404, body = ErrorBody), (status = 410, body = ErrorBody, description = "A fájl már nincs meg")),
    security(("token" = []), ("cookie" = [])))]
pub async fn file(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, req: Request) -> ApiResult<Response> {
    let path: String = sqlx::query_scalar("SELECT path FROM videos WHERE id = $1").bind(id).fetch_optional(&s.pool).await?.ok_or_else(|| ApiError::not_found("videó"))?;
    if !Path::new(&path).is_file() {
        return Err(ApiError::new(StatusCode::GONE, "file_missing", "A videó már nincs meg a szerveren; szkennelés után eltűnik a listából."));
    }
    s.analyzer.playback();
    serve(&path, video_mime(&path), req).await
}

/// Ugyanaz a fájl névvel a címben (`/api/videos/{id}/file/video.mkv`): a Windows Media
/// Foundation a cím kiterjesztéséből tudja meg a konténert; a név tetszőleges, nem számít.
pub async fn file_named(State(s): State<AppState>, UrlPath((id, _name)): UrlPath<(i64, String)>, req: Request) -> ApiResult<Response> {
    file(State(s), UrlPath(id), req).await
}

/// A videó hangsávja FLAC-ban (a forrás minőségében; `Range`-dzsel). Ezt játssza a hangmotor.
#[utoipa::path(get, path = "/api/videos/{id}/audio", tag = "Videók",
    params(("id" = i64, Path, description = "A videó azonosítója")),
    responses(
        (status = 200, description = "FLAC", content_type = "audio/flac"),
        (status = 206, description = "A kért bájttartomány"),
        (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "A hangsáv még nincs kész, vagy nem vonható ki")),
    security(("token" = []), ("cookie" = [])))]
pub async fn audio(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, req: Request) -> ApiResult<Response> {
    let r = sqlx::query("SELECT audio_path, audio_state, audio_error FROM videos WHERE id = $1").bind(id).fetch_optional(&s.pool).await?.ok_or_else(|| ApiError::not_found("videó"))?;
    let state: String = r.get("audio_state");
    let rel: Option<String> = r.get("audio_path");
    match (state.as_str(), rel) {
        ("kesz", Some(rel)) => {
            let file = s.videos.audio_file(&rel);
            if !file.is_file() {
                return Err(ApiError::conflict("audio_missing", "A hangsáv kivonata eltűnt; a következő videószkennelés újra elkészíti."));
            }
            s.analyzer.playback();
            serve(file, "audio/flac", req).await
        }
        ("hiba", _) => Err(ApiError::conflict("audio_failed", r.get::<Option<String>, _>("audio_error").unwrap_or_else(|| "A hangsáv nem vonható ki.".into()))),
        _ => Err(ApiError::conflict("audio_pending", "A hangsáv még készül; pár perc múlva próbáld újra.")),
    }
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct FrameQuery {
    /// Az idő a videóban (ms); a szerver 5 másodpercre kerekíti.
    pub ms: i64,
}

/// Előnézeti képkocka (JPEG, 320 px széles) a videó adott idejénél, 5 másodpercre kerekítve:
/// az idősáv buborékja és a koncert számlistájának bélyegképei. 503 `frames_unavailable`, ha a
/// szerveren nincs ffmpeg.
#[utoipa::path(get, path = "/api/videos/{id}/frame", tag = "Videók",
    params(("id" = i64, Path, description = "A videó azonosítója"), FrameQuery),
    responses(
        (status = 200, description = "JPEG", content_type = "image/jpeg"),
        (status = 404, body = ErrorBody), (status = 503, body = ErrorBody, description = "Nincs ffmpeg a szerveren (`frames_unavailable`)")),
    security(("token" = []), ("cookie" = [])))]
pub async fn frame(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, Query(q): Query<FrameQuery>) -> ApiResult<Response> {
    if !s.videos.frames_available() {
        return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "frames_unavailable", "Előnézeti képkocka nem készíthető ezen a szerveren (nincs ffmpeg)."));
    }
    let r = sqlx::query("SELECT path, hdr, duration_ms FROM videos WHERE id = $1").bind(id).fetch_optional(&s.pool).await?.ok_or_else(|| ApiError::not_found("videó"))?;
    let path: String = r.get("path");
    if !Path::new(&path).is_file() {
        return Err(ApiError::new(StatusCode::GONE, "file_missing", "A videó már nincs meg a szerveren; szkennelés után eltűnik a listából."));
    }
    let duration: i64 = r.get("duration_ms");
    let ms = q.ms.clamp(0, (duration - 1_000).max(0));
    let jpeg = s.videos.frame(id, Path::new(&path), r.get::<Option<String>, _>("hdr").is_some(), ms).await.map_err(ApiError::internal)?;
    Ok(Response::builder()
        .header(axum::http::header::CONTENT_TYPE, "image/jpeg")
        .header(axum::http::header::CACHE_CONTROL, "private, max-age=86400")
        .body(axum::body::Body::from(jpeg))
        .expect("válasz"))
}

/// Egy videómappa.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VideoFolder {
    pub id: i64,
    pub path: String,
    pub video_count: i64,
    pub last_scan_at: Option<DateTime<Utc>>,
    pub last_scan_error: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct NewVideoFolder {
    /// Abszolút út a szerveren.
    pub path: String,
}

async fn video_folders(s: &AppState, id: Option<i64>) -> sqlx::Result<Vec<VideoFolder>> {
    let rows = sqlx::query(
        "SELECT f.id, f.path, f.last_scan_at, f.last_scan_error, (SELECT count(*) FROM videos v WHERE v.folder_id = f.id) AS video_count
         FROM video_folders f WHERE $1::bigint IS NULL OR f.id = $1 ORDER BY f.path",
    )
    .bind(id)
    .fetch_all(&s.pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| VideoFolder { id: r.get("id"), path: r.get("path"), video_count: r.get("video_count"), last_scan_at: r.get("last_scan_at"), last_scan_error: r.get("last_scan_error") })
        .collect())
}

/// A videómappák.
#[utoipa::path(get, path = "/api/video-folders", tag = "Videók", operation_id = "list_video_folders",
    responses((status = 200, body = Vec<VideoFolder>)), security(("token" = []), ("cookie" = [])))]
pub async fn list_folders(State(s): State<AppState>) -> ApiResult<Json<Vec<VideoFolder>>> {
    Ok(Json(video_folders(&s, None).await?))
}

/// Új videómappa; utána elindul a videók szkennelése.
#[utoipa::path(post, path = "/api/video-folders", tag = "Videók", request_body = NewVideoFolder,
    responses((status = 201, body = VideoFolder), (status = 400, body = ErrorBody), (status = 409, body = ErrorBody, description = "Átfedés egy már figyelt mappával")),
    security(("token" = []), ("cookie" = [])))]
pub async fn add_folder(State(s): State<AppState>, Json(body): Json<NewVideoFolder>) -> ApiResult<(StatusCode, Json<VideoFolder>)> {
    let path = super::folders::clean(&body.path);
    if !path.is_absolute() {
        return Err(ApiError::bad_request("invalid_path", "Abszolút utat adj meg (pl. /videok)."));
    }
    if !tokio::fs::metadata(&path).await.is_ok_and(|m| m.is_dir()) {
        return Err(ApiError::bad_request("path_not_found", format!("A szerveren nincs ilyen mappa: {}", path.display())));
    }
    let existing: Vec<String> = sqlx::query_scalar("SELECT path FROM video_folders").fetch_all(&s.pool).await?;
    if let Some(other) = existing.iter().find(|e| path.starts_with(e) || Path::new(e).starts_with(&path)) {
        return Err(ApiError::conflict("folder_overlap", format!("Átfedés a már figyelt mappával: {other}")));
    }
    let id: i64 = sqlx::query_scalar("INSERT INTO video_folders (path) VALUES ($1) RETURNING id").bind(crate::scan::store::path_str(&path)).fetch_one(&s.pool).await?;
    if s.videos.available().is_ok() {
        s.videos.start();
    }
    let folder = video_folders(&s, Some(id)).await?.pop().ok_or_else(|| ApiError::not_found("mappa"))?;
    Ok((StatusCode::CREATED, Json(folder)))
}

/// A videómappa levétele (a fájlokhoz nem nyúl).
#[utoipa::path(delete, path = "/api/video-folders/{id}", tag = "Videók",
    params(("id" = i64, Path, description = "A mappa azonosítója")),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "Épp szkennel")),
    security(("token" = []), ("cookie" = [])))]
pub async fn remove_folder(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<StatusCode> {
    if s.videos.status().running {
        return Err(ApiError::conflict("scan_running", "A videók feldolgozása közben nem vehető le mappa."));
    }
    let n = sqlx::query("DELETE FROM video_folders WHERE id = $1").bind(id).execute(&s.pool).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("mappa"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A videók feldolgozásának állapota.
#[utoipa::path(get, path = "/api/videos/scan", tag = "Videók", operation_id = "video_scan_status",
    responses((status = 200, body = VideoScanStatus)), security(("token" = []), ("cookie" = [])))]
pub async fn scan_status(State(s): State<AppState>) -> Json<VideoScanStatus> {
    Json(s.videos.status())
}

/// A videómappák szkennelése, a hangsávok kivonása és a koncertek számokra bontása.
#[utoipa::path(post, path = "/api/videos/scan", tag = "Videók", operation_id = "start_video_scan",
    responses((status = 202, body = VideoScanStatus), (status = 409, body = ErrorBody, description = "Már fut"), (status = 503, body = ErrorBody, description = "Nincs ffmpeg/ffprobe")),
    security(("token" = []), ("cookie" = [])))]
pub async fn start_scan(State(s): State<AppState>) -> ApiResult<(StatusCode, Json<VideoScanStatus>)> {
    s.videos.available().map_err(|e| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "ffmpeg_missing", e))?;
    if !s.videos.start() {
        return Err(ApiError::conflict("scan_running", "A videók feldolgozása már fut."));
    }
    Ok((StatusCode::ACCEPTED, Json(s.videos.status())))
}

/// A videó adatainak javítása.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VideoPatch {
    pub title: Option<String>,
    /// Üres szöveg: nincs előadó.
    pub artist: Option<String>,
    pub year: Option<i32>,
    /// `klip` vagy `koncert`.
    pub kind: Option<String>,
}

/// A cím, az előadó, az év vagy a fajta javítása.
#[utoipa::path(patch, path = "/api/videos/{id}/edit", tag = "Videók", request_body = VideoPatch,
    params(("id" = i64, Path, description = "A videó azonosítója")),
    responses((status = 200, body = VideoDetails), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn patch(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, Json(p): Json<VideoPatch>) -> ApiResult<Json<VideoDetails>> {
    details(&s, id).await?;
    if let Some(t) = p.title.as_deref().map(str::trim) {
        if t.is_empty() {
            return Err(ApiError::bad_request("invalid_title", "A cím nem lehet üres."));
        }
        sqlx::query("UPDATE videos SET title = $2 WHERE id = $1").bind(id).bind(t).execute(&s.pool).await?;
    }
    if let Some(a) = p.artist.as_deref().map(str::trim) {
        let a = (!a.is_empty()).then_some(a);
        let artist_id: Option<i64> = match a {
            Some(a) => sqlx::query_scalar("SELECT id FROM artists WHERE name_key = $1").bind(crate::text::key(a)).fetch_optional(&s.pool).await?,
            None => None,
        };
        sqlx::query("UPDATE videos SET artist = $2, artist_id = $3 WHERE id = $1").bind(id).bind(a).bind(artist_id).execute(&s.pool).await?;
    }
    if let Some(y) = p.year {
        sqlx::query("UPDATE videos SET year = $2 WHERE id = $1").bind(id).bind((1900..2100).contains(&y).then_some(y)).execute(&s.pool).await?;
    }
    if let Some(k) = p.kind.as_deref() {
        if k != "klip" && k != "koncert" {
            return Err(ApiError::bad_request("invalid_kind", "A fajta „klip” vagy „koncert” lehet."));
        }
        sqlx::query("UPDATE videos SET kind = $2 WHERE id = $1").bind(id).bind(k).execute(&s.pool).await?;
    }
    Ok(Json(details(&s, id).await?))
}

/// A fejezetek kézi beállítása (koncertnél: a számok és a kezdetük). Üres lista: nincsenek.
#[utoipa::path(put, path = "/api/videos/{id}/chapters", tag = "Videók", request_body = Vec<Chapter>,
    params(("id" = i64, Path, description = "A videó azonosítója")),
    responses((status = 200, body = VideoDetails), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn set_chapters(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, Json(list): Json<Vec<Chapter>>) -> ApiResult<Json<VideoDetails>> {
    let v = details(&s, id).await?;
    let spans = validate(&list, v.video.duration_ms).map_err(|e| ApiError::bad_request("invalid_chapters", e))?;
    s.videos.save_chapters(id, &spans, "kezi").await.map_err(ApiError::internal)?;
    Ok(Json(details(&s, id).await?))
}

/// A fejezetek ellenőrzése: növekvő, nem átfedő, a videón belüli szakaszok, címmel.
fn validate(list: &[Chapter], duration_ms: i64) -> Result<Vec<Span>, String> {
    if list.len() > 500 {
        return Err("Legfeljebb 500 fejezet lehet.".into());
    }
    let mut prev_end = 0;
    let mut out = Vec::with_capacity(list.len());
    for (i, c) in list.iter().enumerate() {
        let title = c.title.trim();
        if title.is_empty() {
            return Err(format!("A(z) {}. fejezetnek nincs címe.", i + 1));
        }
        if c.start_ms < prev_end || c.end_ms <= c.start_ms || (duration_ms > 0 && c.end_ms > duration_ms + 1000) {
            return Err(format!("A(z) {}. fejezet („{title}”) ideje hibás: növekvő, nem átfedő, a videón belüli szakaszok kellenek.", i + 1));
        }
        prev_end = c.end_ms;
        out.push(Span { start_ms: c.start_ms, end_ms: c.end_ms, title: title.chars().take(300).collect() });
    }
    Ok(out)
}

/// A fejezetek újrakeresése (a fájlból, vagy a MusicBrainz számlistájából) a háttérben;
/// a kézzel beállítottakat is felülírja.
#[utoipa::path(post, path = "/api/videos/{id}/chapters/detect", tag = "Videók",
    params(("id" = i64, Path, description = "A videó azonosítója")),
    responses((status = 202), (status = 404, body = ErrorBody), (status = 503, body = ErrorBody, description = "Nincs ffmpeg/ffprobe")),
    security(("token" = []), ("cookie" = [])))]
pub async fn detect_chapters(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<StatusCode> {
    details(&s, id).await?;
    s.videos.available().map_err(|e| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "ffmpeg_missing", e))?;
    sqlx::query("UPDATE videos SET chapters_error = NULL WHERE id = $1").bind(id).execute(&s.pool).await?;
    s.videos.redetect(id);
    Ok(StatusCode::ACCEPTED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(start_ms: i64, end_ms: i64, title: &str) -> Chapter {
        Chapter { start_ms, end_ms, title: title.into(), track_id: None, track_quality: None, track_format: None }
    }

    #[test]
    fn fejezetek_ellenorzese() {
        assert_eq!(validate(&[c(0, 1000, " Só és szél "), c(1000, 5000, "Dagály")], 5000).unwrap()[0].title, "Só és szél");
        assert!(validate(&[c(0, 1000, "A"), c(500, 2000, "B")], 5000).is_err(), "átfedés");
        assert!(validate(&[c(0, 1000, " ")], 5000).is_err(), "üres cím");
        assert!(validate(&[c(0, 9000, "A")], 5000).is_err(), "túl hosszú");
        assert!(validate(&[], 5000).unwrap().is_empty());
    }

    #[test]
    fn mime_tipus() {
        assert_eq!(video_mime("/v/a.MKV"), "video/x-matroska");
        assert_eq!(video_mime("/v/a.mp4"), "video/mp4");
    }
}
