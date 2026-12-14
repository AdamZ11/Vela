//! A zenetár böngészése: albumok, előadók, számok, keresés.

use std::collections::HashMap;
use std::path::Path;

use axum::Json;
use axum::extract::{Path as UrlPath, Query, State};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::{IntoParams, ToSchema};

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::text::{format_label, key, like_patterns};

pub const DEFAULT_LIMIT: i64 = 50;
pub const MAX_LIMIT: i64 = 500;

fn limit(l: Option<i64>) -> i64 {
    l.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

pub(crate) fn patterns(q: Option<&str>) -> Option<Vec<String>> {
    q.map(like_patterns).filter(|p| !p.is_empty())
}

fn u32_of(v: Option<i32>) -> Option<u32> {
    v.and_then(|v| u32::try_from(v).ok())
}

pub(crate) fn label(codec: &str, sample_rate: i32, bits: Option<i32>, dsd: bool) -> String {
    format_label(codec, u32::try_from(sample_rate).unwrap_or(0), u32_of(bits), dsd)
}

// ---------------------------------------------------------------------------------------
// Típusok

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRef {
    pub id: i64,
    pub name: String,
}

/// Egy album a listákban.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub id: i64,
    pub title: String,
    pub artist: ArtistRef,
    pub year: Option<u32>,
    pub genre: Option<String>,
    /// A legjobb verzió formátuma, pl. „FLAC 24/96”, „DSD128”.
    pub format: String,
    /// dsd | hires | cd
    pub quality: String,
    pub sample_rate: u32,
    pub bits: Option<u32>,
    pub dsd: bool,
    pub channels: u32,
    pub track_count: u32,
    pub duration_ms: i64,
    /// Hány verzióban van meg (több minőség).
    pub version_count: u32,
    /// A borító azonosítója: `/api/covers/{cover}`.
    pub cover: Option<String>,
    pub added_at: DateTime<Utc>,
    /// album | live (koncertalbum) | ep | single (kislemez)
    pub release_type: String,
    /// A legjobb verzió MQA (a DAC bontja ki, ha bit-perfect kapja).
    pub mqa: bool,
    /// A legjobb verzióban van szókimondó (EXPLICIT) szám.
    pub explicit: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlbumPage {
    pub items: Vec<AlbumSummary>,
    pub total: i64,
}

/// Egy album egy verziója (mappája).
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlbumVersion {
    pub id: i64,
    /// A verzió saját címkéi szerint.
    pub title: String,
    pub artist: ArtistRef,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub format: String,
    pub quality: String,
    pub codec: String,
    pub sample_rate: u32,
    pub bits: Option<u32>,
    pub dsd: bool,
    pub channels: u32,
    pub track_count: u32,
    pub duration_ms: i64,
    pub total_bytes: i64,
    /// A kiadás mappája a szerveren.
    pub dir: String,
    pub cover: Option<String>,
    /// embedded | folder
    pub cover_source: Option<String>,
    /// A mappabeli borítókép neve (pl. `folder.jpg`).
    pub cover_file: Option<String>,
    pub cover_width: Option<u32>,
    pub cover_height: Option<u32>,
    pub added_at: DateTime<Utc>,
    /// Van benne MQA-szám.
    pub mqa: bool,
    /// Van benne szókimondó (EXPLICIT) szám.
    pub explicit: bool,
}

/// Egy szám. Az album adatai is benne vannak, hogy a lejátszási sor önállóan megjeleníthesse.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: i64,
    pub title: String,
    /// Az előadó, ahogy a címkében van.
    pub artist: Option<String>,
    pub artist_id: Option<i64>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    /// Az évszám, ahogy a címkében van.
    pub year: Option<i32>,
    pub duration_ms: Option<i64>,
    pub format: String,
    pub quality: String,
    pub codec: String,
    pub sample_rate: u32,
    pub bits: Option<u32>,
    pub channels: u32,
    pub dsd: bool,
    pub file_size: i64,
    pub file_name: String,
    pub album_id: i64,
    pub version_id: i64,
    pub album_title: String,
    pub album_artist: String,
    pub cover: Option<String>,
    /// MQA-fájl (címke vagy a jel alapján).
    pub mqa: bool,
    /// Az MQA eredeti (stúdió) mintavétele Hz-ben, ha a címke megadja.
    pub mqa_original_rate: Option<u32>,
    /// Szókimondó tartalom (EXPLICIT), a címke szerint.
    pub explicit: bool,
    /// Az elemzés szerinti tempó (BPM); `None`, amíg nincs elemezve.
    pub bpm: Option<f32>,
    /// A hangnem alaphangja angol jelöléssel („C”, „F#”), az elemzés szerint.
    pub key_tonic: Option<String>,
    /// `major` vagy `minor`.
    pub key_scale: Option<String>,
    /// A hangnem Camelot-kódja („8A”).
    pub camelot: Option<String>,
    /// Az integrált hangosság (LUFS, azaz dB a hallott hangerő szerint).
    pub loudness: Option<f32>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TrackPage {
    pub items: Vec<Track>,
    pub total: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetail {
    pub album: AlbumSummary,
    /// Minőség szerint csökkenő sorrendben.
    pub versions: Vec<AlbumVersion>,
    /// A kiválasztott verzió (alapból a legjobb minőségű), ennek a számai jönnek.
    pub version_id: i64,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub id: i64,
    pub name: String,
    /// Albumelőadóként.
    pub album_count: i64,
    pub track_count: i64,
    pub cover: Option<String>,
    /// A legjobb elérhető minőség: dsd | hires | cd.
    pub best_quality: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPage {
    pub items: Vec<ArtistSummary>,
    pub total: i64,
}

/// Hány előadó kezdődik egy betűvel (a betű szerinti ugráshoz).
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistLetter {
    /// Nagybetű ékezet nélkül (`A`–`Z`), a többi (szám, írásjel) `#`.
    pub letter: String,
    pub count: i64,
    /// Az első ilyen betűs előadó helye a név szerinti listában (`offset`). A `#` csoport
    /// elemei nem feltétlenül egymás után jönnek (az írásjeles nevek a betűjüknél állhatnak).
    pub offset: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetail {
    pub artist: ArtistSummary,
    /// Albumelőadóként, év szerint.
    pub albums: Vec<AlbumSummary>,
    /// Más albumain közreműködőként.
    pub appears_on: Vec<AlbumSummary>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub artists: Vec<ArtistSummary>,
    pub albums: Vec<AlbumSummary>,
    pub tracks: Vec<Track>,
}

// ---------------------------------------------------------------------------------------
// Lekérdezések azonosítók alapján (a listák előbb az azonosítókat válogatják ki)

fn reorder<T>(ids: &[i64], items: Vec<T>, id: impl Fn(&T) -> i64) -> Vec<T> {
    let mut by_id: HashMap<i64, T> = items.into_iter().map(|t| (id(&t), t)).collect();
    ids.iter().filter_map(|i| by_id.remove(i)).collect()
}

pub async fn album_summaries(pool: &PgPool, ids: &[i64]) -> sqlx::Result<Vec<AlbumSummary>> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", title AS "title!", artist_id AS "artist_id!", artist_name AS "artist_name!", year, genre,
                  codec AS "codec!", sample_rate AS "sample_rate!", bits, dsd AS "dsd!", channels AS "channels!",
                  quality AS "quality!", track_count AS "track_count!", duration_ms AS "duration_ms!",
                  version_count AS "version_count!", cover, created_at AS "created_at!", release_type AS "release_type!",
                  mqa AS "mqa!", explicit AS "explicit!"
           FROM album_overview WHERE id = ANY($1)"#,
        ids
    )
    .fetch_all(pool)
    .await?;
    let items = rows
        .into_iter()
        .map(|r| AlbumSummary {
            id: r.id,
            format: label(&r.codec, r.sample_rate, r.bits, r.dsd),
            title: r.title,
            artist: ArtistRef { id: r.artist_id, name: r.artist_name },
            year: u32_of(r.year),
            genre: r.genre,
            quality: r.quality,
            sample_rate: u32::try_from(r.sample_rate).unwrap_or(0),
            bits: u32_of(r.bits),
            dsd: r.dsd,
            channels: u32::try_from(r.channels).unwrap_or(0),
            track_count: u32::try_from(r.track_count).unwrap_or(0),
            duration_ms: r.duration_ms,
            version_count: u32::try_from(r.version_count).unwrap_or(0),
            cover: r.cover,
            added_at: r.created_at,
            release_type: r.release_type,
            mqa: r.mqa,
            explicit: r.explicit,
        })
        .collect();
    Ok(reorder(ids, items, |a| a.id))
}

pub async fn track_details(pool: &PgPool, ids: &[i64]) -> sqlx::Result<Vec<Track>> {
    let rows = sqlx::query!(
        r#"SELECT t.id, t.title, t.artist, t.artist_id, t.track_no, t.disc_no, t.year, t.duration_ms, t.codec, t.sample_rate,
                  t.bits, t.channels, t.dsd, t.quality, t.file_size, t.path, v.id AS version_id, v.album_id, t.mqa, t.mqa_original_rate, t.explicit,
                  o.title AS "album_title!", o.artist_name AS "album_artist!", COALESCE(v.cover_hash, o.cover) AS cover
           FROM tracks t
           JOIN album_versions v ON v.id = t.version_id
           JOIN album_overview o ON o.id = v.album_id
           WHERE t.id = ANY($1)"#,
        ids
    )
    .fetch_all(pool)
    .await?;
    let items = rows
        .into_iter()
        .map(|r| Track {
            id: r.id,
            format: label(&r.codec, r.sample_rate, r.bits, r.dsd),
            file_name: Path::new(&r.path).file_name().map_or_else(|| r.path.clone(), |n| n.to_string_lossy().into_owned()),
            title: r.title,
            artist: r.artist,
            artist_id: r.artist_id,
            track_no: u32_of(r.track_no),
            disc_no: u32_of(r.disc_no),
            year: r.year,
            duration_ms: r.duration_ms,
            quality: r.quality,
            codec: r.codec,
            sample_rate: u32::try_from(r.sample_rate).unwrap_or(0),
            bits: u32_of(r.bits),
            channels: u32::try_from(r.channels).unwrap_or(0),
            dsd: r.dsd,
            file_size: r.file_size,
            album_id: r.album_id,
            version_id: r.version_id,
            album_title: r.album_title,
            album_artist: r.album_artist,
            cover: r.cover,
            mqa: r.mqa,
            mqa_original_rate: r.mqa_original_rate.and_then(|x| u32::try_from(x).ok()),
            explicit: r.explicit,
            bpm: None,
            key_tonic: None,
            key_scale: None,
            camelot: None,
            loudness: None,
        })
        .collect::<Vec<_>>();
    let mut items = items;
    add_analysis(pool, &mut items).await?;
    Ok(reorder(ids, items, |t| t.id))
}

/// Az elemzés adatai (tempó, hangnem, hangosság) a számokhoz, ha már elkészült.
async fn add_analysis(pool: &PgPool, items: &mut [Track]) -> sqlx::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let ids: Vec<i64> = items.iter().map(|t| t.id).collect();
    type Row = (i64, Option<f32>, Option<String>, Option<String>, Option<String>, Option<f32>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT track_id, bpm, key_tonic, key_scale, camelot, loudness_lufs
         FROM track_analysis WHERE track_id = ANY($1) AND signal_at IS NOT NULL",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    let mut by_id: HashMap<i64, Row> = rows.into_iter().map(|r| (r.0, r)).collect();
    for t in items {
        if let Some((_, bpm, tonic, scale, camelot, lufs)) = by_id.remove(&t.id) {
            t.bpm = bpm.filter(|b| b.is_finite() && *b > 0.0);
            t.key_tonic = tonic;
            t.key_scale = scale;
            t.camelot = camelot;
            t.loudness = lufs.filter(|l| l.is_finite());
        }
    }
    Ok(())
}

pub async fn artist_summaries(pool: &PgPool, ids: &[i64]) -> sqlx::Result<Vec<ArtistSummary>> {
    let rows = sqlx::query!(
        r#"SELECT ar.id, ar.name,
                  (SELECT count(DISTINCT v.album_id) FROM album_versions v WHERE v.artist_id = ar.id) AS "album_count!",
                  (SELECT count(*) FROM tracks t WHERE t.artist_id = ar.id) AS "track_count!",
                  (SELECT v.cover_hash FROM album_versions v WHERE v.artist_id = ar.id AND v.cover_hash IS NOT NULL
                   ORDER BY v.year DESC NULLS LAST, v.id DESC LIMIT 1) AS cover,
                  (SELECT v.quality FROM album_versions v WHERE v.artist_id = ar.id
                   ORDER BY quality_rank(v.quality) DESC LIMIT 1) AS best_quality
           FROM artists ar WHERE ar.id = ANY($1)"#,
        ids
    )
    .fetch_all(pool)
    .await?;
    let items = rows
        .into_iter()
        .map(|r| ArtistSummary { id: r.id, name: r.name, album_count: r.album_count, track_count: r.track_count, cover: r.cover, best_quality: r.best_quality })
        .collect();
    Ok(reorder(ids, items, |a| a.id))
}

// ---------------------------------------------------------------------------------------
// Albumok

#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum AlbumSort {
    /// Legutóbb hozzáadott elöl.
    #[default]
    Added,
    Title,
    Artist,
    /// Legújabb elöl.
    Year,
}

impl AlbumSort {
    fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Year => "year",
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum QualityFilter {
    Dsd,
    Hires,
    Cd,
    /// MQA-fájlok (minőségtől függetlenül).
    Mqa,
}

impl QualityFilter {
    fn as_str(self) -> &'static str {
        match self {
            Self::Dsd => "dsd",
            Self::Hires => "hires",
            Self::Cd => "cd",
            Self::Mqa => "mqa",
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct AlbumQuery {
    /// Keresés a címben és az előadóban (ékezetfüggetlen, részszavas).
    pub q: Option<String>,
    /// Csak ennek az előadónak az albumai (albumelőadóként).
    pub artist_id: Option<i64>,
    /// Csak az ilyen minőségben is meglévő albumok.
    #[param(inline)]
    pub quality: Option<QualityFilter>,
    pub genre: Option<String>,
    /// Csak ilyen típusú kiadások.
    #[param(inline)]
    pub release: Option<ReleaseFilter>,
    #[param(inline)]
    pub sort: Option<AlbumSort>,
    /// 1–500, alapból 50.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// A kiadás típusa a szűrőben: `album`, `live` (koncertalbumok), `ep` (EP-k és kislemezek).
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseFilter {
    Album,
    Live,
    Ep,
}

impl ReleaseFilter {
    fn types(self) -> Vec<String> {
        let t: &[&str] = match self {
            Self::Album => &["album"],
            Self::Live => &["live"],
            Self::Ep => &["ep", "single"],
        };
        t.iter().map(|s| (*s).to_owned()).collect()
    }
}

/// Albumok listája szűréssel és rendezéssel.
#[utoipa::path(get, path = "/api/albums", tag = "Zenetár", params(AlbumQuery),
    responses((status = 200, body = AlbumPage)), security(("token" = []), ("cookie" = [])))]
pub async fn albums(State(s): State<AppState>, Query(q): Query<AlbumQuery>) -> ApiResult<Json<AlbumPage>> {
    let pats = patterns(q.q.as_deref());
    let quality = q.quality.map(QualityFilter::as_str);
    let genre = q.genre.as_deref().map(|g| g.trim().to_lowercase()).filter(|g| !g.is_empty());
    let sort = q.sort.unwrap_or_default().as_str();
    let release = q.release.map(ReleaseFilter::types);
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM album_overview o
           WHERE ($1::text[] IS NULL OR EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND v.search_key LIKE ALL($1)))
             AND ($2::bigint IS NULL OR EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND v.artist_id = $2))
             AND ($3::text IS NULL OR EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND (v.quality = $3 OR ($3 = 'mqa' AND v.mqa))))
             AND ($4::text IS NULL OR lower(o.genre) = $4)
             AND ($5::text[] IS NULL OR o.release_type = ANY($5))"#,
        pats.as_deref(),
        q.artist_id,
        quality,
        genre,
        release.as_deref(),
    )
    .fetch_one(&s.pool)
    .await?;
    let ids = sqlx::query_scalar!(
        r#"SELECT o.id AS "id!" FROM album_overview o
           WHERE ($1::text[] IS NULL OR EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND v.search_key LIKE ALL($1)))
             AND ($2::bigint IS NULL OR EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND v.artist_id = $2))
             AND ($3::text IS NULL OR EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND (v.quality = $3 OR ($3 = 'mqa' AND v.mqa))))
             AND ($4::text IS NULL OR lower(o.genre) = $4)
             AND ($8::text[] IS NULL OR o.release_type = ANY($8))
           ORDER BY CASE WHEN $5 = 'added' THEN o.created_at END DESC,
                    CASE WHEN $5 = 'year' THEN o.year END DESC NULLS LAST,
                    CASE WHEN $5 = 'artist' THEN o.artist_key END,
                    o.title_key, o.id
           LIMIT $6 OFFSET $7"#,
        pats.as_deref(),
        q.artist_id,
        quality,
        genre,
        sort,
        limit(q.limit),
        q.offset.unwrap_or(0).max(0),
        release.as_deref(),
    )
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(AlbumPage { items: album_summaries(&s.pool, &ids).await?, total }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct AlbumDetailQuery {
    /// A kért verzió; alapból a legjobb minőségű.
    pub version: Option<i64>,
}

pub async fn album_detail(pool: &PgPool, id: i64, version: Option<i64>) -> ApiResult<AlbumDetail> {
    let album = album_summaries(pool, &[id]).await?.pop().ok_or_else(|| ApiError::not_found("album"))?;
    let rows = sqlx::query!(
        r#"SELECT v.id, v.title, v.artist_id, ar.name AS artist_name, v.year, v.genre, v.label, v.catalog_number, v.codec,
                  v.sample_rate, v.bits, v.dsd, v.channels, v.quality, v.track_count, v.duration_ms, v.total_bytes, v.dir,
                  v.cover_hash, v.cover_source, v.cover_file, v.cover_width, v.cover_height, v.created_at, v.mqa, v.explicit
           FROM album_versions v JOIN artists ar ON ar.id = v.artist_id
           WHERE v.album_id = $1
           ORDER BY quality_rank(v.quality) DESC, v.sample_rate DESC, v.bits DESC NULLS LAST, v.id"#,
        id
    )
    .fetch_all(pool)
    .await?;
    let versions: Vec<AlbumVersion> = rows
        .into_iter()
        .map(|r| AlbumVersion {
            id: r.id,
            format: label(&r.codec, r.sample_rate, r.bits, r.dsd),
            title: r.title,
            artist: ArtistRef { id: r.artist_id, name: r.artist_name },
            year: u32_of(r.year),
            genre: r.genre,
            label: r.label,
            catalog_number: r.catalog_number,
            quality: r.quality,
            codec: r.codec,
            sample_rate: u32::try_from(r.sample_rate).unwrap_or(0),
            bits: u32_of(r.bits),
            dsd: r.dsd,
            channels: u32::try_from(r.channels).unwrap_or(0),
            track_count: u32::try_from(r.track_count).unwrap_or(0),
            duration_ms: r.duration_ms,
            total_bytes: r.total_bytes,
            dir: r.dir,
            cover: r.cover_hash,
            cover_source: r.cover_source,
            cover_file: r.cover_file,
            cover_width: u32_of(r.cover_width),
            cover_height: u32_of(r.cover_height),
            added_at: r.created_at,
            mqa: r.mqa,
            explicit: r.explicit,
        })
        .collect();
    let version_id = match version {
        Some(v) if versions.iter().any(|x| x.id == v) => v,
        Some(_) => return Err(ApiError::not_found("verzió ennél az albumnál")),
        None => versions.first().map(|v| v.id).ok_or_else(|| ApiError::not_found("album"))?,
    };
    let track_ids = sqlx::query_scalar!(
        "SELECT id FROM tracks WHERE version_id = $1 ORDER BY disc_no NULLS FIRST, track_no NULLS LAST, path",
        version_id
    )
    .fetch_all(pool)
    .await?;
    Ok(AlbumDetail { album, versions, version_id, tracks: track_details(pool, &track_ids).await? })
}

/// Egy album a verzióival és a kiválasztott verzió számaival.
#[utoipa::path(get, path = "/api/albums/{id}", tag = "Zenetár",
    params(("id" = i64, Path, description = "Az album azonosítója"), AlbumDetailQuery),
    responses((status = 200, body = AlbumDetail), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn album(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, Query(q): Query<AlbumDetailQuery>) -> ApiResult<Json<AlbumDetail>> {
    Ok(Json(album_detail(&s.pool, id, q.version).await?))
}

// ---------------------------------------------------------------------------------------
// Előadók

#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ArtistSort {
    #[default]
    Name,
    /// Legtöbb album elöl.
    Albums,
    /// Legutóbb hozzáadott elöl.
    Added,
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct ArtistQuery {
    pub q: Option<String>,
    /// Csak albumelőadók (alapból igen), hogy a „feat.” előadók ne árasszák el a listát.
    pub album_artists_only: Option<bool>,
    #[param(inline)]
    pub sort: Option<ArtistSort>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// Előadók listája.
#[utoipa::path(get, path = "/api/artists", tag = "Zenetár", params(ArtistQuery),
    responses((status = 200, body = ArtistPage)), security(("token" = []), ("cookie" = [])))]
pub async fn artists(State(s): State<AppState>, Query(q): Query<ArtistQuery>) -> ApiResult<Json<ArtistPage>> {
    let pats = patterns(q.q.as_deref());
    let only = q.album_artists_only.unwrap_or(true);
    let sort = match q.sort.unwrap_or_default() {
        ArtistSort::Name => "name",
        ArtistSort::Albums => "albums",
        ArtistSort::Added => "added",
    };
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM artists ar
           WHERE ($1::text[] IS NULL OR ar.name_key LIKE ALL($1))
             AND (NOT $2 OR EXISTS (SELECT 1 FROM album_versions v WHERE v.artist_id = ar.id))"#,
        pats.as_deref(),
        only
    )
    .fetch_one(&s.pool)
    .await?;
    let ids = sqlx::query_scalar!(
        r#"SELECT ar.id FROM artists ar
           WHERE ($1::text[] IS NULL OR ar.name_key LIKE ALL($1))
             AND (NOT $2 OR EXISTS (SELECT 1 FROM album_versions v WHERE v.artist_id = ar.id))
           ORDER BY CASE WHEN $3 = 'albums' THEN (SELECT count(DISTINCT v.album_id) FROM album_versions v WHERE v.artist_id = ar.id) END DESC,
                    CASE WHEN $3 = 'added' THEN ar.created_at END DESC,
                    ar.name_key, ar.id
           LIMIT $4 OFFSET $5"#,
        pats.as_deref(),
        only,
        sort,
        limit(q.limit),
        q.offset.unwrap_or(0).max(0),
    )
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(ArtistPage { items: artist_summaries(&s.pool, &ids).await?, total }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct ArtistLettersQuery {
    /// Mint a listánál: alapból csak az albumelőadók.
    pub album_artists_only: Option<bool>,
}

/// Az előadók kezdőbetűi a név szerinti listához: betűnként a darabszám és az első helye.
#[utoipa::path(get, path = "/api/artists/letters", tag = "Zenetár", operation_id = "artist_letters", params(ArtistLettersQuery),
    responses((status = 200, body = Vec<ArtistLetter>)), security(("token" = []), ("cookie" = [])))]
pub async fn artist_letters(State(s): State<AppState>, Query(q): Query<ArtistLettersQuery>) -> ApiResult<Json<Vec<ArtistLetter>>> {
    let only = q.album_artists_only.unwrap_or(true);
    // A helyek a név szerinti lista sorrendjéből (ugyanaz a rendezés, mint az `/api/artists`-nál).
    let rows = sqlx::query!(
        r#"WITH a AS (
               SELECT ar.name_key, row_number() OVER (ORDER BY ar.name_key, ar.id) - 1 AS pos
               FROM artists ar
               WHERE (NOT $1 OR EXISTS (SELECT 1 FROM album_versions v WHERE v.artist_id = ar.id)))
           SELECT CASE WHEN left(name_key, 1) BETWEEN 'a' AND 'z' THEN upper(left(name_key, 1)) ELSE '#' END AS "letter!",
                  count(*) AS "count!", min(pos) AS "offset!"
           FROM a GROUP BY 1 ORDER BY 3"#,
        only
    )
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(rows.into_iter().map(|r| ArtistLetter { letter: r.letter, count: r.count, offset: r.offset }).collect()))
}

/// Egy előadó az albumaival.
#[utoipa::path(get, path = "/api/artists/{id}", tag = "Zenetár",
    params(("id" = i64, Path, description = "Az előadó azonosítója")),
    responses((status = 200, body = ArtistDetail), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn artist(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<Json<ArtistDetail>> {
    let artist = artist_summaries(&s.pool, &[id]).await?.pop().ok_or_else(|| ApiError::not_found("előadó"))?;
    let own = sqlx::query_scalar!(
        r#"SELECT o.id AS "id!" FROM album_overview o
           WHERE EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND v.artist_id = $1)
           ORDER BY o.year NULLS LAST, o.title_key"#,
        id
    )
    .fetch_all(&s.pool)
    .await?;
    let appears = sqlx::query_scalar!(
        r#"SELECT o.id AS "id!" FROM album_overview o
           WHERE EXISTS (SELECT 1 FROM tracks t JOIN album_versions v ON v.id = t.version_id WHERE v.album_id = o.id AND t.artist_id = $1)
             AND NOT EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = o.id AND v.artist_id = $1)
           ORDER BY o.year NULLS LAST, o.title_key"#,
        id
    )
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(ArtistDetail { artist, albums: album_summaries(&s.pool, &own).await?, appears_on: album_summaries(&s.pool, &appears).await? }))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct SimilarArtistsQuery {
    /// 1–30, alapból 12.
    pub limit: Option<i64>,
}

/// Hasonló előadók a zenetárból: az előadó számainak átlagos hangzása (az elemzés
/// beágyazása) alapján a legközelebbiek. Üres, ha az előadó számai még nincsenek elemezve.
#[utoipa::path(get, path = "/api/artists/{id}/similar", tag = "Zenetár", operation_id = "similar_artists",
    params(("id" = i64, Path, description = "Az előadó azonosítója"), SimilarArtistsQuery),
    responses((status = 200, body = Vec<ArtistSummary>)), security(("token" = []), ("cookie" = [])))]
pub async fn similar_artists(
    State(s): State<AppState>,
    UrlPath(id): UrlPath<i64>,
    Query(q): Query<SimilarArtistsQuery>,
) -> ApiResult<Json<Vec<ArtistSummary>>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "WITH ta AS (
             SELECT COALESCE(t.artist_id, v.artist_id) AS artist_id, a.embedding
             FROM track_analysis a JOIN tracks t ON t.id = a.track_id JOIN album_versions v ON v.id = t.version_id
             WHERE a.embedding IS NOT NULL),
         c AS (SELECT avg(embedding) AS e FROM ta WHERE artist_id = $1),
         ar AS (SELECT artist_id, avg(embedding) AS e FROM ta WHERE artist_id IS NOT NULL AND artist_id <> $1 GROUP BY artist_id)
         SELECT ar.artist_id FROM ar, c WHERE c.e IS NOT NULL ORDER BY ar.e <=> c.e LIMIT $2",
    )
    .bind(id)
    .bind(q.limit.unwrap_or(12).clamp(1, 30))
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(artist_summaries(&s.pool, &ids).await?))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct TopTracksQuery {
    /// 1–20, alapból 5.
    pub limit: Option<i64>,
}

/// Az előadó legnépszerűbb számai ezen a szerveren: a legtöbbet meghallgatottak (minden
/// felhasználó lejátszásai), egyenlőségnél a többször kedvencnek jelölt elöl. Csak olyan szám
/// kerül bele, amit már meghallgattak vagy kedvencnek jelöltek; üres, ha még nincs ilyen.
#[utoipa::path(get, path = "/api/artists/{id}/top", tag = "Zenetár", operation_id = "artist_top_tracks",
    params(("id" = i64, Path, description = "Az előadó azonosítója"), TopTracksQuery),
    responses((status = 200, body = Vec<Track>)), security(("token" = []), ("cookie" = [])))]
pub async fn artist_top_tracks(
    State(s): State<AppState>,
    UrlPath(id): UrlPath<i64>,
    Query(q): Query<TopTracksQuery>,
) -> ApiResult<Json<Vec<Track>>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "WITH mine AS (
             SELECT t.id FROM tracks t
             JOIN album_overview o ON o.best_version_id = t.version_id
             WHERE t.artist_id = $1 OR o.artist_id = $1),
         p AS (SELECT track_id, count(*) AS n FROM plays WHERE track_id IN (SELECT id FROM mine) GROUP BY track_id),
         f AS (SELECT track_id, count(*) AS n FROM favorite_tracks WHERE track_id IN (SELECT id FROM mine) GROUP BY track_id)
         SELECT m.id FROM mine m
         LEFT JOIN p ON p.track_id = m.id
         LEFT JOIN f ON f.track_id = m.id
         WHERE COALESCE(p.n, 0) + COALESCE(f.n, 0) > 0
         ORDER BY COALESCE(p.n, 0) DESC, COALESCE(f.n, 0) DESC, m.id
         LIMIT $2",
    )
    .bind(id)
    .bind(q.limit.unwrap_or(5).clamp(1, 20))
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(track_details(&s.pool, &ids).await?))
}

// ---------------------------------------------------------------------------------------
// Számok és keresés

#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum TrackSort {
    /// Legutóbb hozzáadott elöl (albumonként a sorszám szerint).
    #[default]
    Added,
    Title,
    Artist,
    Album,
    /// Legújabb elöl.
    Year,
    /// Leghosszabb elöl.
    Duration,
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct TrackQuery {
    /// Szűrés a címben, előadóban, albumban (ékezetfüggetlen, részszavas).
    pub q: Option<String>,
    #[param(inline)]
    pub quality: Option<QualityFilter>,
    /// Csak ennek az előadónak a számai (a szám előadójaként vagy albumelőadóként).
    pub artist_id: Option<i64>,
    #[param(inline)]
    pub sort: Option<TrackSort>,
    /// Oszlop szerinti rendezés (a számlista oszlopfejéről); ha meg van adva, a `sort` helyett
    /// ez számít. A hiányzó értékek (pl. nem elemzett szám) mindkét irányban a végén.
    #[param(inline)]
    pub by: Option<TrackColumn>,
    /// Csökkenő sorrend a `by` szerint.
    pub desc: Option<bool>,
    /// 1–500, alapból 50.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// A számlista oszlopai, amelyek szerint rendezni lehet.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TrackColumn {
    Title,
    Album,
    Bpm,
    Key,
    Loudness,
    Format,
    Duration,
}

impl TrackColumn {
    /// A rendező kifejezés (fix szöveg, nem a kérésből).
    fn order_expr(self) -> &'static str {
        match self {
            Self::Title => "lower(t.title)",
            Self::Album => "o.title_key",
            Self::Bpm => "a.bpm",
            // A Camelot-kerék sorrendje: 1A, 1B, 2A … 12B.
            Self::Key => "(NULLIF(regexp_replace(a.camelot, '[^0-9]', '', 'g'), '')::int * 2 + CASE WHEN a.camelot LIKE '%B' THEN 1 ELSE 0 END)",
            Self::Loudness => "a.loudness_lufs",
            Self::Format => "(quality_rank(t.quality) * 1000000000::bigint + t.sample_rate::bigint * 100 + COALESCE(t.bits, 0))",
            Self::Duration => "t.duration_ms",
        }
    }
}

/// Minden szám egy listában (a „Dalok” nézet). Albumonként csak a legjobb verzió számai
/// jönnek, hogy egy szám ne szerepeljen többször.
#[utoipa::path(get, path = "/api/tracks", tag = "Zenetár", operation_id = "list_tracks", params(TrackQuery),
    responses((status = 200, body = TrackPage)), security(("token" = []), ("cookie" = [])))]
pub async fn tracks(State(s): State<AppState>, Query(q): Query<TrackQuery>) -> ApiResult<Json<TrackPage>> {
    let pats = patterns(q.q.as_deref());
    let quality = q.quality.map(QualityFilter::as_str);
    let sort = match q.sort.unwrap_or_default() {
        TrackSort::Added => "added",
        TrackSort::Title => "title",
        TrackSort::Artist => "artist",
        TrackSort::Album => "album",
        TrackSort::Year => "year",
        TrackSort::Duration => "duration",
    };
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM tracks t
           JOIN album_overview o ON o.best_version_id = t.version_id
           WHERE ($1::text[] IS NULL OR t.search_key LIKE ALL($1))
             AND ($2::text IS NULL OR t.quality = $2 OR ($2 = 'mqa' AND t.mqa))
             AND ($3::bigint IS NULL OR t.artist_id = $3 OR o.artist_id = $3)"#,
        pats.as_deref(),
        quality,
        q.artist_id,
    )
    .fetch_one(&s.pool)
    .await?;
    if let Some(by) = q.by {
        let dir = if q.desc.unwrap_or(false) { "DESC" } else { "ASC" };
        let sql = format!(
            "SELECT t.id FROM tracks t
             JOIN album_overview o ON o.best_version_id = t.version_id
             LEFT JOIN track_analysis a ON a.track_id = t.id AND a.signal_at IS NOT NULL
             WHERE ($1::text[] IS NULL OR t.search_key LIKE ALL($1))
               AND ($2::text IS NULL OR t.quality = $2 OR ($2 = 'mqa' AND t.mqa))
               AND ($3::bigint IS NULL OR t.artist_id = $3 OR o.artist_id = $3)
             ORDER BY {} {dir} NULLS LAST, o.title_key, o.id, t.disc_no NULLS FIRST, t.track_no NULLS LAST, t.path
             LIMIT $4 OFFSET $5",
            by.order_expr()
        );
        let ids: Vec<i64> = sqlx::query_scalar(&sql)
            .bind(pats.as_deref())
            .bind(quality)
            .bind(q.artist_id)
            .bind(limit(q.limit))
            .bind(q.offset.unwrap_or(0).max(0))
            .fetch_all(&s.pool)
            .await?;
        return Ok(Json(TrackPage { items: track_details(&s.pool, &ids).await?, total }));
    }
    let ids = sqlx::query_scalar!(
        r#"SELECT t.id FROM tracks t
           JOIN album_overview o ON o.best_version_id = t.version_id
           LEFT JOIN artists ta ON ta.id = t.artist_id
           WHERE ($1::text[] IS NULL OR t.search_key LIKE ALL($1))
             AND ($2::text IS NULL OR t.quality = $2 OR ($2 = 'mqa' AND t.mqa))
             AND ($3::bigint IS NULL OR t.artist_id = $3 OR o.artist_id = $3)
           ORDER BY CASE WHEN $4 = 'added' THEN o.created_at END DESC,
                    CASE WHEN $4 = 'title' THEN lower(t.title) END,
                    CASE WHEN $4 = 'artist' THEN COALESCE(ta.name_key, o.artist_key) END,
                    CASE WHEN $4 = 'year' THEN COALESCE(t.year, o.year) END DESC NULLS LAST,
                    CASE WHEN $4 = 'duration' THEN t.duration_ms END DESC NULLS LAST,
                    o.title_key, o.id, t.disc_no NULLS FIRST, t.track_no NULLS LAST, t.path
           LIMIT $5 OFFSET $6"#,
        pats.as_deref(),
        quality,
        q.artist_id,
        sort,
        limit(q.limit),
        q.offset.unwrap_or(0).max(0),
    )
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(TrackPage { items: track_details(&s.pool, &ids).await?, total }))
}

/// Egy szám adatai.
#[utoipa::path(get, path = "/api/tracks/{id}", tag = "Zenetár",
    params(("id" = i64, Path, description = "A szám azonosítója")),
    responses((status = 200, body = Track), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn track(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<Json<Track>> {
    track_details(&s.pool, &[id]).await?.pop().map(Json).ok_or_else(|| ApiError::not_found("szám"))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SearchQuery {
    /// A keresett szöveg (ékezetfüggetlen, minden szónak illeszkednie kell).
    pub q: String,
    /// Kategóriánként legfeljebb ennyi találat (1–50, alapból 10; számokból a duplája).
    pub limit: Option<i64>,
}

/// Keresés előadókra, albumokra és számokra egyszerre.
#[utoipa::path(get, path = "/api/search", tag = "Zenetár", params(SearchQuery),
    responses((status = 200, body = SearchResult)), security(("token" = []), ("cookie" = [])))]
pub async fn search(State(s): State<AppState>, Query(q): Query<SearchQuery>) -> ApiResult<Json<SearchResult>> {
    let Some(pats) = patterns(Some(&q.q)) else {
        return Ok(Json(SearchResult { artists: vec![], albums: vec![], tracks: vec![] }));
    };
    let k = key(&q.q);
    let n = q.limit.unwrap_or(10).clamp(1, 50);
    let artist_ids = sqlx::query_scalar!(
        "SELECT id FROM artists WHERE name_key LIKE ALL($1) ORDER BY similarity(name_key, $2) DESC, name_key LIMIT $3",
        &pats,
        k,
        n
    )
    .fetch_all(&s.pool)
    .await?;
    let album_ids = sqlx::query_scalar!(
        r#"SELECT v.album_id AS "id!" FROM album_versions v WHERE v.search_key LIKE ALL($1)
           GROUP BY v.album_id ORDER BY max(similarity(v.search_key, $2)) DESC, v.album_id LIMIT $3"#,
        &pats,
        k,
        n
    )
    .fetch_all(&s.pool)
    .await?;
    let track_ids = sqlx::query_scalar!(
        "SELECT id FROM tracks WHERE search_key LIKE ALL($1) ORDER BY similarity(search_key, $2) DESC, id LIMIT $3",
        &pats,
        k,
        n * 2
    )
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(SearchResult {
        artists: artist_summaries(&s.pool, &artist_ids).await?,
        albums: album_summaries(&s.pool, &album_ids).await?,
        tracks: track_details(&s.pool, &track_ids).await?,
    }))
}
