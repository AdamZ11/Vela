//! „Javításra vár”: hiányzó borítók és adatok, címkézetlen fájlok, olvashatatlan fájlok,
//! duplikátumok – és az albumok összevonása, szétválasztása.

use axum::Json;
use axum::extract::{Path as UrlPath, State};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use super::library::{AlbumDetail, AlbumSummary, Track, album_detail, album_summaries, track_details};
use crate::scan::store;

/// Kategóriánként ennyi tételt ad vissza (a darabszám mindig a teljes).
const ITEMS: i64 = 50;

/// Egy album a javítási listákon: a mappájával (ahol a fájlok vannak) és a verzióival.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IssueAlbum {
    #[serde(flatten)]
    pub album: AlbumSummary,
    /// A legjobb verzió mappája.
    pub dir: String,
    /// Az album összes verziójának mérete.
    pub total_bytes: i64,
    /// Az album verzióinak azonosítói (az összevonás visszavonásához).
    pub version_ids: Vec<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AlbumIssues {
    pub count: i64,
    pub items: Vec<IssueAlbum>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TrackIssues {
    pub count: i64,
    pub items: Vec<Track>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnreadableFile {
    pub path: String,
    pub message: String,
    pub seen_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FileIssues {
    pub count: i64,
    pub items: Vec<UnreadableFile>,
}

/// Azonos című és előadójú, külön albumként szereplő kiadások (pl. CD-rip és 24/96).
#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateGroup {
    pub albums: Vec<IssueAlbum>,
}

/// Az albumok összefoglalója a mappájukkal és verzióikkal, a megadott sorrendben.
async fn issue_albums(pool: &sqlx::PgPool, ids: &[i64]) -> sqlx::Result<Vec<IssueAlbum>> {
    let rows = sqlx::query!(
        r#"SELECT o.id AS "id!", b.dir,
                  (SELECT COALESCE(sum(v.total_bytes), 0)::bigint FROM album_versions v WHERE v.album_id = o.id) AS "total_bytes!",
                  (SELECT array_agg(v.id ORDER BY v.id) FROM album_versions v WHERE v.album_id = o.id) AS "version_ids!"
           FROM album_overview o JOIN album_versions b ON b.id = o.best_version_id
           WHERE o.id = ANY($1)"#,
        ids
    )
    .fetch_all(pool)
    .await?;
    let mut extra: std::collections::HashMap<i64, _> = rows.into_iter().map(|r| (r.id, (r.dir, r.total_bytes, r.version_ids))).collect();
    let albums = album_summaries(pool, ids)
        .await?
        .into_iter()
        .filter_map(|album| {
            let (dir, total_bytes, version_ids) = extra.remove(&album.id)?;
            Some(IssueAlbum { album, dir, total_bytes, version_ids })
        })
        .collect();
    Ok(albums)
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryIssues {
    /// Albumok borító nélkül.
    pub missing_cover: AlbumIssues,
    /// Számok előadó vagy évszám nélkül.
    pub missing_info: TrackIssues,
    /// Albumok, amelyekben címke nélküli fájl van (pl. DFF).
    pub untagged: AlbumIssues,
    /// Valószínűleg ugyanaz az album több példányban: összevonhatók.
    pub duplicates: Vec<DuplicateGroup>,
    /// Olvashatatlan (sérült vagy ismeretlen formátumú) fájlok.
    pub unreadable: FileIssues,
}

/// A javításra váró tételek.
#[utoipa::path(get, path = "/api/library/issues", tag = "Javítás", operation_id = "library_issues",
    responses((status = 200, body = LibraryIssues)), security(("token" = []), ("cookie" = [])))]
pub async fn list(State(s): State<AppState>) -> ApiResult<Json<LibraryIssues>> {
    let pool = &s.pool;

    let no_cover_count = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM album_overview WHERE cover IS NULL"#).fetch_one(pool).await?;
    let no_cover = sqlx::query_scalar!(r#"SELECT id AS "id!" FROM album_overview WHERE cover IS NULL ORDER BY artist_key, title_key LIMIT $1"#, ITEMS)
        .fetch_all(pool)
        .await?;

    let info_count = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM tracks WHERE artist IS NULL OR year IS NULL"#).fetch_one(pool).await?;
    let info = sqlx::query_scalar!("SELECT id FROM tracks WHERE artist IS NULL OR year IS NULL ORDER BY path LIMIT $1", ITEMS)
        .fetch_all(pool)
        .await?;

    let untagged_count = sqlx::query_scalar!(
        r#"SELECT count(DISTINCT v.album_id) AS "n!" FROM album_versions v WHERE EXISTS (SELECT 1 FROM tracks t WHERE t.version_id = v.id AND NOT t.tagged)"#
    )
    .fetch_one(pool)
    .await?;
    let untagged = sqlx::query_scalar!(
        r#"SELECT DISTINCT v.album_id AS "id!" FROM album_versions v WHERE EXISTS (SELECT 1 FROM tracks t WHERE t.version_id = v.id AND NOT t.tagged)
           ORDER BY 1 LIMIT $1"#,
        ITEMS
    )
    .fetch_all(pool)
    .await?;

    let groups = sqlx::query_scalar!(
        r#"SELECT array_agg(DISTINCT album_id ORDER BY album_id) AS "ids!" FROM album_versions
           GROUP BY title_key, artist_id HAVING count(DISTINCT album_id) > 1
           ORDER BY min(title_key) LIMIT $1"#,
        ITEMS
    )
    .fetch_all(pool)
    .await?;
    let mut duplicates = Vec::with_capacity(groups.len());
    for ids in groups {
        duplicates.push(DuplicateGroup { albums: issue_albums(pool, &ids).await? });
    }

    let unreadable_count = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM scan_problems"#).fetch_one(pool).await?;
    let unreadable = sqlx::query_as!(UnreadableFile, "SELECT path, message, seen_at FROM scan_problems ORDER BY path LIMIT $1", ITEMS)
        .fetch_all(pool)
        .await?;

    Ok(Json(LibraryIssues {
        missing_cover: AlbumIssues { count: no_cover_count, items: issue_albums(pool, &no_cover).await? },
        missing_info: TrackIssues { count: info_count, items: track_details(pool, &info).await? },
        untagged: AlbumIssues { count: untagged_count, items: issue_albums(pool, &untagged).await? },
        duplicates,
        unreadable: FileIssues { count: unreadable_count, items: unreadable },
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MergeAlbums {
    /// Ezeknek az albumoknak a verziói átkerülnek a célalbumhoz.
    pub album_ids: Vec<i64>,
}

/// Albumok összevonása: a megadott albumok verziói a célalbum verziói lesznek (A/B
/// verzióváltó). Az album adatai a legkorábban hozzáadott verzióé maradnak.
#[utoipa::path(post, path = "/api/albums/{id}/merge", tag = "Javítás", request_body = MergeAlbums,
    params(("id" = i64, Path, description = "A célalbum")),
    responses((status = 200, body = AlbumDetail), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn merge(State(s): State<AppState>, UrlPath(id): UrlPath<i64>, Json(body): Json<MergeAlbums>) -> ApiResult<Json<AlbumDetail>> {
    let mut others = body.album_ids.clone();
    others.sort_unstable();
    others.dedup();
    if others.is_empty() || others.contains(&id) {
        return Err(ApiError::bad_request("invalid_merge", "Adj meg legalább egy másik albumot (a célalbum nem lehet köztük)."));
    }
    let mut tx = s.pool.begin().await?;
    let found = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM albums WHERE id = $1 OR id = ANY($2)"#, id, &others)
        .fetch_one(&mut *tx)
        .await?;
    if found != i64::try_from(others.len() + 1).unwrap_or(i64::MAX) {
        return Err(ApiError::not_found("album (a célalbum vagy az összevonandók egyike)"));
    }
    sqlx::query!("UPDATE album_versions SET album_id = $1 WHERE album_id = ANY($2)", id, &others).execute(&mut *tx).await?;
    // A kedvencek az összevont albumra kerülnek (a régiek a törléssel együtt eltűnnek).
    sqlx::query!(
        "INSERT INTO favorite_albums (user_id, album_id, created_at)
         SELECT user_id, $1, min(created_at) FROM favorite_albums WHERE album_id = ANY($2) GROUP BY user_id
         ON CONFLICT DO NOTHING",
        id,
        &others
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("DELETE FROM albums WHERE id = ANY($1)", &others).execute(&mut *tx).await?;
    tx.commit().await?;
    tracing::info!(album = id, merged = ?others, "albumok összevonva");
    Ok(Json(album_detail(&s.pool, id, None).await?))
}

/// Egy verzió leválasztása az albumáról: saját albumot kap (az összevonás visszavonása).
#[utoipa::path(post, path = "/api/versions/{id}/detach", tag = "Javítás",
    params(("id" = i64, Path, description = "A verzió azonosítója")),
    responses((status = 200, body = AlbumDetail, description = "Az új album"), (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "Az album egyetlen verziója")),
    security(("token" = []), ("cookie" = [])))]
pub async fn detach(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<Json<AlbumDetail>> {
    let mut tx = s.pool.begin().await?;
    let row = sqlx::query!(
        r#"SELECT v.album_id, (SELECT count(*) FROM album_versions o WHERE o.album_id = v.album_id) AS "versions!"
           FROM album_versions v WHERE v.id = $1"#,
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("verzió"))?;
    if row.versions < 2 {
        return Err(ApiError::conflict("only_version", "Ez az album egyetlen verziója, nincs mitől leválasztani."));
    }
    let album = sqlx::query_scalar!("INSERT INTO albums DEFAULT VALUES RETURNING id").fetch_one(&mut *tx).await?;
    sqlx::query!("UPDATE album_versions SET album_id = $1 WHERE id = $2", album, id).execute(&mut *tx).await?;
    tx.commit().await?;
    store::remove_orphans(&s.pool).await?;
    Ok(Json(album_detail(&s.pool, album, None).await?))
}
