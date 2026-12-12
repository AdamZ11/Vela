//! Metaadatok (admin): hiányos albumok, az album adatainak és borítójának javítása, online
//! egyeztetés a MusicBrainzzel.
//!
//! A javítás az adatbázisba kerül ([`crate::edits`]), a zenei fájlokhoz a szerver nem nyúl.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Extension, Path as UrlPath, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::AppState;
use super::account::CurrentUser;
use super::error::{ApiError, ApiResult, ErrorBody};
use super::library::{AlbumSummary, album_summaries, label, patterns};
use crate::edits::{self, AlbumEdit, CoverEdit, TrackEdit};
use crate::metadata::{self, CoverSize, ReleaseCandidate, ReleaseDetails, SearchQuery};
use crate::scan::group::{ReleaseType, UNKNOWN_ARTIST, VARIOUS_ARTISTS};
use crate::scan::{StartError, store};
use crate::settings;

/// A szöveges mezők legnagyobb hossza (karakter).
const MAX_TEXT: usize = 500;
/// A feltölthető borítókép legnagyobb mérete.
pub const MAX_COVER_UPLOAD: usize = 20 * 1024 * 1024;

/// Ami az albumnál hiányzik. A kiadó és a katalógusszám nem számít hiánynak: a legtöbb
/// fájlban nincs benne, és a lejátszáshoz nem kell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum MissingField {
    Cover,
    Artist,
    Year,
    Genre,
}

fn missing(cover: bool, artist: &str, year: bool, genre: bool) -> Vec<MissingField> {
    [(MissingField::Cover, !cover), (MissingField::Artist, artist == UNKNOWN_ARTIST), (MissingField::Year, !year), (MissingField::Genre, !genre)]
        .into_iter()
        .filter_map(|(f, m)| m.then_some(f))
        .collect()
}

#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum MetadataFilter {
    /// Hiányzik a borító, az előadó, az év vagy a műfaj.
    #[default]
    Incomplete,
    All,
    /// Az adminban javított albumok, a legutóbb javított elöl.
    Edited,
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct MetadataQuery {
    /// Alapból a hiányos albumok.
    #[param(inline)]
    pub filter: Option<MetadataFilter>,
    /// Keresés a címben és az előadóban.
    pub q: Option<String>,
    /// 1–500, alapból 50.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// Egy album a metaadat-listán.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MetadataAlbum {
    #[serde(flatten)]
    pub album: AlbumSummary,
    pub missing: Vec<MissingField>,
    /// Van-e az adminban javított mezője.
    pub edited: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MetadataAlbumPage {
    pub items: Vec<MetadataAlbum>,
    /// A szűrésnek megfelelő albumok száma.
    pub total: i64,
    /// A keresésnek megfelelő albumok közül: összesen, hiányos, javított.
    pub all: i64,
    pub incomplete: i64,
    pub edited: i64,
}

/// Albumok a metaadatok javításához.
#[utoipa::path(get, path = "/api/metadata/albums", tag = "Metaadatok", params(MetadataQuery),
    responses((status = 200, body = MetadataAlbumPage)), security(("token" = []), ("cookie" = [])))]
pub async fn metadata_albums(State(s): State<AppState>, Query(q): Query<MetadataQuery>) -> ApiResult<Json<MetadataAlbumPage>> {
    let pats = patterns(q.q.as_deref());
    let filter = q.filter.unwrap_or_default();
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);
    let counts = sqlx::query!(
        r#"SELECT count(*) AS "all!",
                  count(*) FILTER (WHERE o.cover IS NULL OR o.artist_name = $2 OR o.year IS NULL OR o.genre IS NULL) AS "incomplete!",
                  count(*) FILTER (WHERE EXISTS (SELECT 1 FROM album_edits e WHERE e.album_id = o.id)) AS "edited!"
           FROM album_overview o
           WHERE ($1::text[] IS NULL OR EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND v.search_key LIKE ALL($1)))"#,
        pats.as_deref(),
        UNKNOWN_ARTIST
    )
    .fetch_one(&s.pool)
    .await?;
    let (incomplete, edited) = (matches!(filter, MetadataFilter::Incomplete), matches!(filter, MetadataFilter::Edited));
    let ids = sqlx::query_scalar!(
        r#"SELECT o.id AS "id!" FROM album_overview o
           LEFT JOIN album_edits e ON e.album_id = o.id
           WHERE ($1::text[] IS NULL OR EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND v.search_key LIKE ALL($1)))
             AND (NOT $2 OR o.cover IS NULL OR o.artist_name = $4 OR o.year IS NULL OR o.genre IS NULL)
             AND (NOT $3 OR e.album_id IS NOT NULL)
           ORDER BY CASE WHEN $3 THEN e.updated_at END DESC NULLS LAST, o.artist_key, o.title_key, o.id
           LIMIT $5 OFFSET $6"#,
        pats.as_deref(),
        incomplete,
        edited,
        UNKNOWN_ARTIST,
        limit,
        offset
    )
    .fetch_all(&s.pool)
    .await?;
    let edited_ids: Vec<i64> = sqlx::query_scalar!("SELECT album_id FROM album_edits WHERE album_id = ANY($1)", &ids).fetch_all(&s.pool).await?;
    let items = album_summaries(&s.pool, &ids)
        .await?
        .into_iter()
        .map(|album| MetadataAlbum {
            missing: missing(album.cover.is_some(), &album.artist.name, album.year.is_some(), album.genre.is_some()),
            edited: edited_ids.contains(&album.id),
            album,
        })
        .collect();
    let total = match filter {
        MetadataFilter::Incomplete => counts.incomplete,
        MetadataFilter::All => counts.all,
        MetadataFilter::Edited => counts.edited,
    };
    Ok(Json(MetadataAlbumPage { items, total, all: counts.all, incomplete: counts.incomplete, edited: counts.edited }))
}

/// Egy szám a szerkesztőben.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MetadataTrack {
    pub id: i64,
    pub disc_no: Option<i32>,
    pub track_no: Option<i32>,
    pub title: String,
    /// A szám saját előadója; ha nincs, az albumé.
    pub artist: Option<String>,
    /// Pl. „FLAC 24/96”, „DSF DSD128”.
    pub format: String,
    /// dsd | hires | cd
    pub quality: String,
    pub duration_ms: Option<i64>,
    pub file_name: String,
    /// Az adminban javították-e.
    pub edited: bool,
}

/// Egy album adatai a szerkesztőben. Az adatok az album első verziójáé (ahogy a zenetárban
/// látszik), a mappa, a fájlok és a számok a legjobb minőségűé.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlbumMetadata {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub musicbrainz_release_id: Option<String>,
    /// album | live (koncertalbum) | ep | single (kislemez)
    pub release_type: String,
    /// A borító azonosítója: `/api/covers/{cover}`.
    pub cover: Option<String>,
    pub cover_width: Option<i32>,
    pub cover_height: Option<i32>,
    /// embedded | folder | musicbrainz | upload
    pub cover_source: Option<String>,
    /// A borítókép neve a mappában (pl. `folder.jpg`), ha onnan van.
    pub cover_file: Option<String>,
    pub dir: String,
    pub file_count: i64,
    pub total_bytes: i64,
    /// Hány verzióban van meg: a javítás mindegyikre érvényes.
    pub version_count: i64,
    pub missing: Vec<MissingField>,
    /// A javított mezők: title, artist, year, genre, label, catalogNumber, musicbrainzReleaseId, releaseType, cover.
    pub edited_fields: Vec<String>,
    pub edited_at: Option<DateTime<Utc>>,
    pub tracks: Vec<MetadataTrack>,
}

async fn load_album(pool: &sqlx::PgPool, id: i64) -> ApiResult<AlbumMetadata> {
    let a = sqlx::query!(
        r#"SELECT o.id AS "id!", o.title AS "title!", o.artist_name AS "artist!", o.year, o.genre, o.cover, o.release_type AS "release_type!",
                  o.best_version_id AS "best!", o.version_count AS "version_count!",
                  p.label, p.catalog_number, p.musicbrainz_release_id,
                  b.dir AS "dir!", b.total_bytes AS "total_bytes!",
                  (SELECT count(*) FROM tracks t WHERE t.version_id = o.best_version_id) AS "file_count!",
                  c.cover_width, c.cover_height, c.cover_source, c.cover_file,
                  e.fields AS "fields?", e.updated_at AS "edited_at?"
           FROM album_overview o
           JOIN LATERAL (SELECT * FROM album_versions v WHERE v.album_id = o.id ORDER BY v.id LIMIT 1) p ON true
           JOIN album_versions b ON b.id = o.best_version_id
           LEFT JOIN LATERAL (SELECT v.cover_width, v.cover_height, v.cover_source, v.cover_file FROM album_versions v
                              WHERE v.album_id = o.id AND v.cover_hash = o.cover
                              ORDER BY v.id = o.best_version_id DESC, v.id LIMIT 1) c ON true
           LEFT JOIN album_edits e ON e.album_id = o.id
           WHERE o.id = $1"#,
        id
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::not_found("album"))?;
    let tracks = sqlx::query!(
        r#"SELECT t.id, t.disc_no, t.track_no, t.title, t.artist, t.duration_ms, t.codec, t.sample_rate, t.bits, t.dsd, t.quality, t.path,
                  EXISTS (SELECT 1 FROM track_edits e WHERE e.track_id = t.id) AS "edited!"
           FROM tracks t WHERE t.version_id = $1 ORDER BY t.disc_no NULLS FIRST, t.track_no NULLS LAST, t.path"#,
        a.best
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|t| MetadataTrack {
        id: t.id,
        disc_no: t.disc_no,
        track_no: t.track_no,
        format: label(&t.codec, t.sample_rate, t.bits, t.dsd),
        quality: t.quality,
        file_name: Path::new(&t.path).file_name().map_or_else(|| t.path.clone(), |n| n.to_string_lossy().into_owned()),
        title: t.title,
        artist: t.artist,
        duration_ms: t.duration_ms,
        edited: t.edited,
    })
    .collect();
    let edit: AlbumEdit = a.fields.and_then(|f| serde_json::from_value(f).ok()).unwrap_or_default();
    Ok(AlbumMetadata {
        missing: missing(a.cover.is_some(), &a.artist, a.year.is_some(), a.genre.is_some()),
        edited_fields: edit.fields().into_iter().map(str::to_owned).collect(),
        edited_at: a.edited_at,
        id: a.id,
        title: a.title,
        artist: a.artist,
        year: a.year,
        genre: a.genre,
        label: a.label,
        catalog_number: a.catalog_number,
        musicbrainz_release_id: a.musicbrainz_release_id,
        release_type: a.release_type,
        cover: a.cover,
        cover_width: a.cover_width,
        cover_height: a.cover_height,
        cover_source: a.cover_source,
        cover_file: a.cover_file,
        dir: a.dir,
        file_count: a.file_count,
        total_bytes: a.total_bytes,
        version_count: a.version_count,
        tracks,
    })
}

/// Egy album adatai a szerkesztéshez.
#[utoipa::path(get, path = "/api/metadata/albums/{id}", tag = "Metaadatok", params(("id" = i64, Path)),
    responses((status = 200, body = AlbumMetadata), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn album_metadata(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<Json<AlbumMetadata>> {
    Ok(Json(load_album(&s.pool, id).await?))
}

/// Borító a Cover Art Archive-ból.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MusicbrainzCover {
    pub release_id: String,
    /// Ha a kiadásnak nincs borítója, a kiadáscsoporté.
    pub release_group_id: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TrackUpdate {
    pub id: i64,
    pub title: String,
    /// Üres: az album előadója.
    pub artist: Option<String>,
}

/// Az album adatai, ahogy a szerkesztőben vannak. Ami nem változott, az a fájlok szerint marad
/// (a következő szkennelés is frissíti); ami változott, az javításként megmarad.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlbumMetadataUpdate {
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub musicbrainz_release_id: Option<String>,
    /// album | live | ep | single; ha nincs megadva, marad.
    pub release_type: Option<String>,
    /// Új borító: a feltöltött kép azonosítója (`POST /api/metadata/covers`).
    pub cover_upload: Option<String>,
    /// Új borító a Cover Art Archive-ból.
    pub cover_musicbrainz: Option<MusicbrainzCover>,
    /// A módosítandó számok; amelyik nincs itt, az marad.
    #[serde(default)]
    pub tracks: Vec<TrackUpdate>,
}

fn text(value: Option<&str>, field: &str) -> ApiResult<Option<String>> {
    let v = value.map(str::trim).filter(|v| !v.is_empty());
    if v.is_some_and(|v| v.chars().count() > MAX_TEXT) {
        return Err(ApiError::bad_request("invalid_metadata", format!("Túl hosszú: {field} (legfeljebb {MAX_TEXT} karakter).")));
    }
    Ok(v.map(str::to_owned))
}

fn required(value: &str, field: &str) -> ApiResult<String> {
    text(Some(value), field)?.ok_or_else(|| ApiError::bad_request("invalid_metadata", format!("Nem lehet üres: {field}.")))
}

/// A javítás frissítése: ami eltér a mostanitól, az javítás lesz.
fn change<T: PartialEq + Clone>(edit: &mut Option<Option<T>>, current: &Option<T>, new: &Option<T>) {
    if new != current {
        *edit = Some(new.clone());
    }
}

fn image_size(data: &[u8]) -> (Option<i32>, Option<i32>) {
    let dims = image::ImageReader::new(Cursor::new(data)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
    match dims {
        Some((w, h)) => (i32::try_from(w).ok(), i32::try_from(h).ok()),
        None => (None, None),
    }
}

async fn ensure_online(s: &AppState) -> ApiResult<()> {
    if settings::load(&s.pool).await?.online_metadata {
        Ok(())
    } else {
        Err(ApiError::conflict("online_disabled", "Az online metaadatok ki vannak kapcsolva (Beállítások → Online források)."))
    }
}

fn unavailable(e: String) -> ApiError {
    tracing::warn!(error = %e, "MusicBrainz-hiba");
    ApiError::new(StatusCode::BAD_GATEWAY, "metadata_unavailable", "A MusicBrainz most nem érhető el; próbáld újra kicsit később.")
}

async fn musicbrainz_cover(s: &AppState, c: &MusicbrainzCover) -> ApiResult<CoverEdit> {
    ensure_online(s).await?;
    let group = c.release_group_id.clone().filter(|g| metadata::is_mbid(g));
    if !metadata::is_mbid(&c.release_id) {
        return Err(ApiError::bad_request("invalid_mbid", "Érvénytelen MusicBrainz-azonosító."));
    }
    let (mb, release) = (s.musicbrainz.clone(), c.release_id.clone());
    let data = tokio::task::spawn_blocking(move || mb.front_cover(&release, group.as_deref(), CoverSize::Large))
        .await?
        .map_err(unavailable)?
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no_cover", "Ehhez a kiadáshoz nincs borító a Cover Art Archive-ban."))?;
    let store = s.covers.clone();
    let (hash, (width, height)) = tokio::task::spawn_blocking(move || store.save(&data[..]).map(|h| (h, image_size(&data[..]))))
        .await?
        .map_err(|_| ApiError::new(StatusCode::BAD_GATEWAY, "metadata_unavailable", "A Cover Art Archive képe nem JPEG vagy PNG."))?;
    Ok(CoverEdit { hash, source: "musicbrainz".into(), width, height })
}

async fn uploaded_cover(s: &AppState, id: &str) -> ApiResult<CoverEdit> {
    let store = s.covers.clone();
    let id = id.to_owned();
    let found = tokio::task::spawn_blocking(move || {
        let (path, _) = store.original(&id)?;
        let data = std::fs::read(path).ok()?;
        Some((id, image_size(&data)))
    })
    .await?;
    let (hash, (width, height)) = found.ok_or_else(|| ApiError::bad_request("unknown_cover", "Nincs ilyen feltöltött borító."))?;
    Ok(CoverEdit { hash, source: "upload".into(), width, height })
}

/// Az album adatainak mentése. A választ a javított állapot.
#[utoipa::path(put, path = "/api/metadata/albums/{id}", tag = "Metaadatok", params(("id" = i64, Path)), request_body = AlbumMetadataUpdate,
    responses((status = 200, body = AlbumMetadata), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "Online borítót kért, de az online metaadatok ki vannak kapcsolva"),
        (status = 502, body = ErrorBody, description = "A MusicBrainz vagy a Cover Art Archive nem érhető el")),
    security(("token" = []), ("cookie" = [])))]
pub async fn update_album_metadata(
    State(s): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    UrlPath(id): UrlPath<i64>,
    Json(body): Json<AlbumMetadataUpdate>,
) -> ApiResult<Json<AlbumMetadata>> {
    let current = load_album(&s.pool, id).await?;

    let title = required(&body.title, "az album címe")?;
    let artist = required(&body.artist, "az album előadója")?;
    if body.year.is_some_and(|y| !(1000..=2100).contains(&y)) {
        return Err(ApiError::bad_request("invalid_metadata", "Az év 1000 és 2100 közötti szám legyen."));
    }
    if body.release_type.as_deref().is_some_and(|t| ReleaseType::from_api(t).is_none()) {
        return Err(ApiError::bad_request("invalid_metadata", "A kiadás típusa album, live, ep vagy single lehet."));
    }
    let mbid = text(body.musicbrainz_release_id.as_deref(), "a MusicBrainz-azonosító")?.map(|m| m.to_lowercase());
    if mbid.as_deref().is_some_and(|m| !metadata::is_mbid(m)) {
        return Err(ApiError::bad_request("invalid_mbid", "Érvénytelen MusicBrainz-azonosító."));
    }
    let cover = match (&body.cover_upload, &body.cover_musicbrainz) {
        (Some(_), Some(_)) => return Err(ApiError::bad_request("invalid_metadata", "Egyszerre csak egy új borító adható meg.")),
        (Some(upload), None) => Some(uploaded_cover(&s, upload).await?),
        (None, Some(mb)) => Some(musicbrainz_cover(&s, mb).await?),
        (None, None) => None,
    };

    let mut conn = s.pool.acquire().await?;
    let mut edit = edits::album_edit(&mut conn, id).await?;
    if title != current.title {
        edit.title = Some(title);
    }
    if artist != current.artist {
        edit.artist = Some(artist);
    }
    change(&mut edit.year, &current.year, &body.year);
    change(&mut edit.genre, &current.genre, &text(body.genre.as_deref(), "a műfaj")?);
    change(&mut edit.label, &current.label, &text(body.label.as_deref(), "a kiadó")?);
    change(&mut edit.catalog_number, &current.catalog_number, &text(body.catalog_number.as_deref(), "a katalógusszám")?);
    change(&mut edit.musicbrainz_release_id, &current.musicbrainz_release_id, &mbid);
    if let Some(t) = body.release_type.filter(|t| *t != current.release_type) {
        edit.release_type = Some(t);
    }
    if cover.is_some() {
        edit.cover = cover;
    }

    // A számok: csak az album számai módosíthatók.
    let ids: Vec<i64> = body.tracks.iter().map(|t| t.id).collect();
    let rows = sqlx::query!(
        r#"SELECT t.id, t.title, t.artist, e.fields AS "fields?" FROM tracks t
           JOIN album_versions v ON v.id = t.version_id LEFT JOIN track_edits e ON e.track_id = t.id
           WHERE v.album_id = $1 AND t.id = ANY($2)"#,
        id,
        &ids
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut tracks: HashMap<i64, _> = rows.into_iter().map(|r| (r.id, r)).collect();
    let mut track_edits = Vec::new();
    for t in &body.tracks {
        let row = tracks.remove(&t.id).ok_or_else(|| ApiError::bad_request("invalid_metadata", format!("A(z) {} azonosítójú szám nem ennek az albumnak a része.", t.id)))?;
        let mut e: TrackEdit = row.fields.and_then(|f| serde_json::from_value(f).ok()).unwrap_or_default();
        let before = e.clone();
        let new_title = required(&t.title, "a szám címe")?;
        if new_title != row.title {
            e.title = Some(new_title);
        }
        change(&mut e.artist, &row.artist, &text(t.artist.as_deref(), "a szám előadója")?);
        if e != before {
            track_edits.push((t.id, e));
        }
    }

    let mut tx = s.pool.begin().await?;
    if !edit.is_empty() || !track_edits.is_empty() {
        // Csak a számok javításakor is lesz sor: így látszik a „Javított” listán.
        let fields = serde_json::to_value(&edit).map_err(ApiError::internal)?;
        sqlx::query!(
            "INSERT INTO album_edits (album_id, fields, updated_by) VALUES ($1, $2, $3)
             ON CONFLICT (album_id) DO UPDATE SET fields = EXCLUDED.fields, updated_by = EXCLUDED.updated_by, updated_at = now()",
            id,
            fields,
            me.id
        )
        .execute(&mut *tx)
        .await?;
    }
    for (track, e) in &track_edits {
        let fields = serde_json::to_value(e).map_err(ApiError::internal)?;
        sqlx::query!(
            "INSERT INTO track_edits (track_id, fields) VALUES ($1, $2)
             ON CONFLICT (track_id) DO UPDATE SET fields = EXCLUDED.fields, updated_at = now()",
            track,
            fields
        )
        .execute(&mut *tx)
        .await?;
    }
    let mut artists = HashMap::new();
    edits::apply_album(&mut tx, &mut artists, id).await?;
    let versions: Vec<i64> = sqlx::query_scalar!("SELECT id FROM album_versions WHERE album_id = $1", id).fetch_all(&mut *tx).await?;
    edits::apply_tracks(&mut tx, &mut artists, &versions).await?;
    tx.commit().await?;
    store::remove_orphans(&s.pool).await?;
    tracing::info!(album = id, fields = ?edit.fields(), tracks = track_edits.len(), "metaadatok javítva");
    Ok(Json(load_album(&s.pool, id).await?))
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MetadataReset {
    /// Az album a visszaállítás után: a fájlok adatai szerint másik albumba is kerülhetett.
    /// Üres, ha a mappát nem sikerült azonnal újraolvasni.
    pub album_id: Option<i64>,
    /// Ha nem sikerült azonnal újraolvasni: elindult-e helyette a szkennelés (ha már fut egy,
    /// a következő olvassa újra).
    pub scan_started: bool,
}

/// A javítások törlése: az album (és a számai) újra a fájlok szerint. A mappát azonnal
/// újraolvassa; ha ez nem megy (fut egy szkennelés, nem érhető el), szkennelést indít.
#[utoipa::path(delete, path = "/api/metadata/albums/{id}", tag = "Metaadatok", params(("id" = i64, Path)),
    responses((status = 200, body = MetadataReset), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn reset_album_metadata(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<Json<MetadataReset>> {
    let dirs: Vec<(i64, String, i64)> = sqlx::query!(
        r#"SELECT folder_id, dir, max(seen_scan) AS "seen_scan!" FROM album_versions WHERE album_id = $1 GROUP BY folder_id, dir ORDER BY dir"#,
        id
    )
    .fetch_all(&s.pool)
    .await?
    .into_iter()
    .map(|r| (r.folder_id, r.dir, r.seen_scan))
    .collect();
    let Some((_, first_dir, _)) = dirs.first().cloned() else {
        return Err(ApiError::not_found("album"));
    };
    let mut tx = s.pool.begin().await?;
    sqlx::query!(
        "DELETE FROM track_edits WHERE track_id IN (SELECT t.id FROM tracks t JOIN album_versions v ON v.id = t.version_id WHERE v.album_id = $1)",
        id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("DELETE FROM album_edits WHERE album_id = $1", id).execute(&mut *tx).await?;
    // Ha az azonnali újraolvasás nem sikerül, a következő szkennelés biztosan beolvassa.
    sqlx::query!("UPDATE album_versions SET fingerprint = '' WHERE dir IN (SELECT dir FROM album_versions WHERE album_id = $1)", id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let folders: Vec<i64> = dirs.iter().map(|d| d.0).collect();
    if s.scanner.reread(dirs).await? {
        let album_id = sqlx::query_scalar!("SELECT album_id FROM album_versions WHERE dir = $1 ORDER BY id LIMIT 1", first_dir).fetch_optional(&s.pool).await?;
        tracing::info!(album = id, now = album_id, "metaadat-javítások törölve, a mappa újraolvasva");
        return Ok(Json(MetadataReset { album_id, scan_started: false }));
    }
    let folder = folders.iter().all(|&f| f == folders[0]).then(|| folders[0]);
    let scan_started = match s.scanner.start(folder, false).await {
        Ok(_) => true,
        Err(StartError::AlreadyRunning | StartError::UnknownFolder) => false,
        Err(StartError::Db(e)) => return Err(e.into()),
    };
    tracing::info!(album = id, scan_started, "metaadat-javítások törölve");
    Ok(Json(MetadataReset { album_id: None, scan_started }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UploadedCover {
    /// A borító azonosítója: mentéskor a `coverUpload` mezőbe, előnézet: `/api/covers/{id}`.
    pub id: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

/// Borítókép feltöltése (JPEG vagy PNG, legfeljebb 20 MB). Az albumra a mentéskor kerül rá.
#[utoipa::path(post, path = "/api/metadata/covers", tag = "Metaadatok",
    request_body(content = Vec<u8>, content_type = "image/jpeg", description = "JPEG vagy PNG kép"),
    responses((status = 200, body = UploadedCover), (status = 400, body = ErrorBody), (status = 413, description = "Túl nagy kép")),
    security(("token" = []), ("cookie" = [])))]
pub async fn upload_cover(State(s): State<AppState>, body: Bytes) -> ApiResult<Json<UploadedCover>> {
    let store = s.covers.clone();
    let saved = tokio::task::spawn_blocking(move || store.save(&body).map(|id| (id, image_size(&body)))).await?;
    match saved {
        Ok((id, (width, height))) => Ok(Json(UploadedCover { id, width, height })),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Err(ApiError::bad_request("invalid_image", "Csak JPEG vagy PNG kép tölthető fel.")),
        Err(e) => Err(e.into()),
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MatchQuery {
    /// A keresett cím (alapból az albumé).
    pub title: Option<String>,
    /// A keresett előadó (alapból az albumé; üresen csak a címre keres).
    pub artist: Option<String>,
}

/// Lehetséges kiadások a MusicBrainzen. A szerver elküldi az album címét, előadóját és a számok
/// számát.
#[utoipa::path(get, path = "/api/metadata/albums/{id}/matches", tag = "Metaadatok", params(("id" = i64, Path), MatchQuery),
    responses((status = 200, body = Vec<ReleaseCandidate>), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "Az online metaadatok ki vannak kapcsolva"),
        (status = 502, body = ErrorBody, description = "A MusicBrainz nem érhető el")),
    security(("token" = []), ("cookie" = [])))]
pub async fn album_matches(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, Query(q): Query<MatchQuery>) -> ApiResult<Json<Vec<ReleaseCandidate>>> {
    ensure_online(&s).await?;
    let a = sqlx::query!(r#"SELECT o.title AS "title!", o.artist_name AS "artist!", o.track_count AS "track_count!" FROM album_overview o WHERE o.id = $1"#, id)
        .fetch_optional(&s.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("album"))?;
    let title = q.title.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).unwrap_or(a.title);
    // Üres előadóval (szándékosan kitörölve) csak a címre keres.
    let artist = q.artist.map_or(a.artist, |t| t.trim().to_owned());
    let artist = match artist.as_str() {
        "" | UNKNOWN_ARTIST => None,
        VARIOUS_ARTISTS => Some("Various Artists".to_owned()),
        _ => Some(artist),
    };
    let query = SearchQuery { title, artist, track_count: u32::try_from(a.track_count).ok() };
    let mb = s.musicbrainz.clone();
    let found = tokio::task::spawn_blocking(move || mb.search(&query)).await?.map_err(unavailable)?;
    Ok(Json(found))
}

/// Egy MusicBrainz-kiadás részletei a számokkal.
#[utoipa::path(get, path = "/api/metadata/releases/{mbid}", tag = "Metaadatok", params(("mbid" = String, Path)),
    responses((status = 200, body = ReleaseDetails), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody), (status = 502, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn musicbrainz_release(State(s): State<AppState>, UrlPath(mbid): UrlPath<String>) -> ApiResult<Json<ReleaseDetails>> {
    ensure_online(&s).await?;
    if !metadata::is_mbid(&mbid) {
        return Err(ApiError::bad_request("invalid_mbid", "Érvénytelen MusicBrainz-azonosító."));
    }
    let mb = s.musicbrainz.clone();
    let found = tokio::task::spawn_blocking(move || mb.release(&mbid)).await?.map_err(unavailable)?;
    Ok(Json(found.ok_or_else(|| ApiError::not_found("kiadás"))?))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReleaseCoverQuery {
    /// A kiadáscsoport: ha a kiadásnak nincs borítója, ezé.
    pub group: Option<String>,
    /// `thumb`: 250 px-es bélyegkép (a találatlistához); alapból 500 px-es előnézet.
    pub size: Option<String>,
}

/// A kiadás borítójának előnézete (500 vagy 250 px) a Cover Art Archive-ból. A „nincs borító”
/// választ is egy óráig tárolhatja a böngésző.
#[utoipa::path(get, path = "/api/metadata/releases/{mbid}/cover", tag = "Metaadatok", params(("mbid" = String, Path), ReleaseCoverQuery),
    responses((status = 200, description = "JPEG vagy PNG kép", content_type = "image/jpeg"), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody), (status = 502, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn release_cover(State(s): State<AppState>, UrlPath(mbid): UrlPath<String>, Query(q): Query<ReleaseCoverQuery>) -> ApiResult<Response> {
    ensure_online(&s).await?;
    let mb = s.musicbrainz.clone();
    let size = if q.size.as_deref() == Some("thumb") { CoverSize::Thumb } else { CoverSize::Preview };
    let found = tokio::task::spawn_blocking(move || mb.front_cover(&mbid, q.group.as_deref(), size)).await?.map_err(unavailable)?;
    let Some(data) = found else {
        let mut res = ApiError::new(StatusCode::NOT_FOUND, "no_cover", "Ehhez a kiadáshoz nincs borító a Cover Art Archive-ban.").into_response();
        res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=3600"));
        return Ok(res);
    };
    let mime = if data.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" };
    let mut res = Vec::clone(&data).into_response();
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=86400"));
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_missing_fields() {
        assert_eq!(missing(false, UNKNOWN_ARTIST, false, false), [MissingField::Cover, MissingField::Artist, MissingField::Year, MissingField::Genre]);
        assert!(missing(true, "Lidia Mare", true, true).is_empty());
    }

    #[test]
    fn edits_only_what_changed() {
        let mut edit = None;
        change(&mut edit, &Some(1999), &Some(1999));
        assert_eq!(edit, None);
        change(&mut edit, &Some(1999), &None);
        assert_eq!(edit, Some(None));
        assert_eq!(text(Some("  "), "x").unwrap(), None);
        assert_eq!(text(Some(" Jazz "), "x").unwrap().as_deref(), Some("Jazz"));
        assert!(required(" ", "x").is_err());
        assert!(text(Some(&"a".repeat(MAX_TEXT + 1)), "x").is_err());
    }
}
