//! Lejátszási listák: felhasználónként, egyedi névvel; a számok sorrendje húzással állítható.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use utoipa::{IntoParams, ToSchema};

use super::AppState;
use super::account::CurrentUser;
use super::error::{ApiError, ApiResult, ErrorBody};
use super::library::{Track, track_details};
use crate::text::key;

/// Egy listán legfeljebb ennyi szám lehet.
pub const MAX_ITEMS: i64 = 10_000;
const MAX_NAME: usize = 100;
const MAX_DESCRIPTION: usize = 1000;

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub track_count: i64,
    pub duration_ms: i64,
    /// Az első (legfeljebb) 32 különböző borító a mozaikhoz (a lista sorrendjében).
    pub covers: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Szerepel-e rajta a `containsTrack` paraméterben kért szám (csak akkor van megadva).
    pub contains_track: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistItem {
    /// A tétel azonosítója (ugyanaz a szám többször is szerepelhet a listán).
    pub item_id: i64,
    pub added_at: DateTime<Utc>,
    pub track: Track,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub playlist: PlaylistSummary,
    /// A lista sorrendjében.
    pub items: Vec<PlaylistItem>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistCreate {
    pub name: String,
    pub description: Option<String>,
    /// Ezek a számok rögtön rákerülnek, ebben a sorrendben.
    #[serde(default)]
    pub track_ids: Vec<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistUpdate {
    pub name: Option<String>,
    /// Üres szöveggel törlődik.
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistAdd {
    pub track_ids: Vec<i64>,
    /// Ide kerülnek (0 = a lista elejére); alapból a végére.
    pub position: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistMove {
    /// Az új helye a listában (0 = első).
    pub position: i64,
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct PlaylistListQuery {
    /// Megadva minden listánál jelzi, hogy rajta van-e ez a szám (a „Hozzáadás listához” lapnak).
    pub contains_track: Option<i64>,
}

fn clean_name(name: &str) -> ApiResult<(String, String)> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(ApiError::bad_request("invalid_name", "Adj nevet a listának."));
    }
    if name.chars().count() > MAX_NAME {
        return Err(ApiError::bad_request("invalid_name", format!("A név legfeljebb {MAX_NAME} karakter lehet.")));
    }
    let k = key(&name);
    let k = if k.is_empty() { name.to_lowercase() } else { k };
    Ok((name, k))
}

fn clean_description(d: Option<&str>) -> ApiResult<Option<String>> {
    let d = d.map(str::trim).filter(|d| !d.is_empty());
    if d.is_some_and(|d| d.chars().count() > MAX_DESCRIPTION) {
        return Err(ApiError::bad_request("invalid_description", format!("A leírás legfeljebb {MAX_DESCRIPTION} karakter lehet.")));
    }
    Ok(d.map(str::to_owned))
}

fn name_taken() -> ApiError {
    ApiError::conflict("name_taken", "Ilyen nevű lista már van.")
}

fn unique_violation(e: &sqlx::Error) -> bool {
    e.as_database_error().is_some_and(|d| d.is_unique_violation())
}

async fn summaries(pool: &PgPool, user_id: i64, id: Option<i64>, contains: Option<i64>) -> sqlx::Result<Vec<PlaylistSummary>> {
    let rows = sqlx::query!(
        r#"SELECT p.id, p.name, p.description, p.created_at, p.updated_at,
                  (SELECT count(*) FROM playlist_items i WHERE i.playlist_id = p.id) AS "track_count!",
                  (SELECT COALESCE(sum(t.duration_ms), 0)::bigint FROM playlist_items i JOIN tracks t ON t.id = i.track_id
                   WHERE i.playlist_id = p.id) AS "duration_ms!",
                  ARRAY(SELECT x.cover FROM (
                          SELECT v.cover_hash AS cover, min(i.position) AS pos
                          FROM playlist_items i JOIN tracks t ON t.id = i.track_id JOIN album_versions v ON v.id = t.version_id
                          WHERE i.playlist_id = p.id AND v.cover_hash IS NOT NULL
                          GROUP BY v.cover_hash ORDER BY pos LIMIT 4) x) AS "covers!",
                  CASE WHEN $3::bigint IS NULL THEN NULL
                       ELSE EXISTS (SELECT 1 FROM playlist_items i WHERE i.playlist_id = p.id AND i.track_id = $3) END AS contains
           FROM playlists p
           WHERE p.user_id = $1 AND ($2::bigint IS NULL OR p.id = $2)
           ORDER BY p.name_key, p.id"#,
        user_id,
        id,
        contains
    )
    .fetch_all(pool)
    .await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let mut covers = mosaic_covers(pool, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|r| PlaylistSummary {
            id: r.id,
            name: r.name,
            description: r.description,
            track_count: r.track_count,
            duration_ms: r.duration_ms,
            covers: covers.remove(&r.id).unwrap_or(r.covers),
            created_at: r.created_at,
            updated_at: r.updated_at,
            contains_track: r.contains,
        })
        .collect())
}

/// A mozaik borítói listánként: az első legfeljebb 32 különböző borító a lista sorrendjében.
async fn mosaic_covers(pool: &PgPool, ids: &[i64]) -> sqlx::Result<std::collections::HashMap<i64, Vec<String>>> {
    let mut out = std::collections::HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT playlist_id, cover FROM (
             SELECT playlist_id, cover, row_number() OVER (PARTITION BY playlist_id ORDER BY pos) AS n, pos
             FROM (SELECT i.playlist_id, v.cover_hash AS cover, min(i.position) AS pos
                   FROM playlist_items i JOIN tracks t ON t.id = i.track_id JOIN album_versions v ON v.id = t.version_id
                   WHERE i.playlist_id = ANY($1) AND v.cover_hash IS NOT NULL
                   GROUP BY i.playlist_id, v.cover_hash) x
         ) y WHERE n <= 32 ORDER BY playlist_id, pos",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?;
    for (id, cover) in rows {
        out.entry(id).or_insert_with(Vec::new).push(cover);
    }
    Ok(out)
}

async fn summary(pool: &PgPool, user_id: i64, id: i64) -> ApiResult<PlaylistSummary> {
    summaries(pool, user_id, Some(id), None).await?.pop().ok_or_else(|| ApiError::not_found("lista"))
}

/// A lista zárolása módosításhoz (csak a saját listák).
async fn lock(tx: &mut PgConnection, user_id: i64, id: i64) -> ApiResult<()> {
    sqlx::query_scalar!("SELECT id FROM playlists WHERE id = $1 AND user_id = $2 FOR UPDATE", id, user_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::not_found("lista"))?;
    Ok(())
}

async fn item_ids(tx: &mut PgConnection, id: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar!("SELECT id FROM playlist_items WHERE playlist_id = $1 ORDER BY position, id", id).fetch_all(&mut *tx).await
}

async fn renumber(tx: &mut PgConnection, order: &[i64]) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE playlist_items p SET position = (v.ord - 1)::integer FROM unnest($1::bigint[]) WITH ORDINALITY AS v(id, ord) WHERE p.id = v.id",
        order
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn touch(tx: &mut PgConnection, id: i64) -> sqlx::Result<()> {
    sqlx::query!("UPDATE playlists SET updated_at = now() WHERE id = $1", id).execute(&mut *tx).await?;
    Ok(())
}

/// Számok beszúrása a megadott helyre (alapból a végére). A nem létező számok hibát adnak.
async fn insert_tracks(tx: &mut PgConnection, id: i64, track_ids: &[i64], position: Option<i64>) -> ApiResult<()> {
    if track_ids.is_empty() {
        return Ok(());
    }
    let existing = sqlx::query_scalar!(r#"SELECT count(DISTINCT id) AS "n!" FROM tracks WHERE id = ANY($1)"#, track_ids).fetch_one(&mut *tx).await?;
    let mut wanted = track_ids.to_vec();
    wanted.sort_unstable();
    wanted.dedup();
    if existing != i64::try_from(wanted.len()).unwrap_or(i64::MAX) {
        return Err(ApiError::not_found("szám (valamelyik a kértek közül)"));
    }
    let mut order = item_ids(tx, id).await?;
    let count = i64::try_from(order.len() + track_ids.len()).unwrap_or(i64::MAX);
    if count > MAX_ITEMS {
        return Err(ApiError::bad_request("playlist_full", format!("Egy listán legfeljebb {MAX_ITEMS} szám lehet.")));
    }
    let at = position.map_or(order.len(), |p| usize::try_from(p.max(0)).unwrap_or(usize::MAX).min(order.len()));
    let new_ids = sqlx::query_scalar!(
        "INSERT INTO playlist_items (playlist_id, track_id, position)
         SELECT $1, u.id, 0 FROM unnest($2::bigint[]) WITH ORDINALITY AS u(id, ord) ORDER BY u.ord
         RETURNING id",
        id,
        track_ids
    )
    .fetch_all(&mut *tx)
    .await?;
    // A RETURNING a beszúrás sorrendjében adja vissza az azonosítókat (identity, növekvő).
    let mut new_ids = new_ids;
    new_ids.sort_unstable();
    order.splice(at..at, new_ids);
    renumber(tx, &order).await?;
    Ok(())
}

/// A saját lejátszási listák, név szerint.
#[utoipa::path(get, path = "/api/playlists", tag = "Listák", operation_id = "list_playlists", params(PlaylistListQuery),
    responses((status = 200, body = Vec<PlaylistSummary>)), security(("token" = []), ("cookie" = [])))]
pub async fn list(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Query(q): Query<PlaylistListQuery>) -> ApiResult<Json<Vec<PlaylistSummary>>> {
    Ok(Json(summaries(&s.pool, me.id, None, q.contains_track).await?))
}

/// Új lista (akár rögtön számokkal).
#[utoipa::path(post, path = "/api/playlists", tag = "Listák", operation_id = "create_playlist", request_body = PlaylistCreate,
    responses(
        (status = 201, body = PlaylistSummary),
        (status = 400, body = ErrorBody, description = "Üres vagy túl hosszú név"),
        (status = 404, body = ErrorBody, description = "Valamelyik szám nem létezik"),
        (status = 409, body = ErrorBody, description = "Ilyen nevű lista már van")),
    security(("token" = []), ("cookie" = [])))]
pub async fn create(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Json(body): Json<PlaylistCreate>) -> ApiResult<(StatusCode, Json<PlaylistSummary>)> {
    let (name, name_key) = clean_name(&body.name)?;
    let description = clean_description(body.description.as_deref())?;
    let mut tx = s.pool.begin().await?;
    let id = sqlx::query_scalar!(
        "INSERT INTO playlists (user_id, name, name_key, description) VALUES ($1, $2, $3, $4) RETURNING id",
        me.id,
        name,
        name_key,
        description
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| if unique_violation(&e) { name_taken() } else { e.into() })?;
    insert_tracks(&mut tx, id, &body.track_ids, None).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(summary(&s.pool, me.id, id).await?)))
}

/// Egy lista a számaival.
#[utoipa::path(get, path = "/api/playlists/{id}", tag = "Listák", operation_id = "get_playlist",
    params(("id" = i64, Path, description = "A lista azonosítója")),
    responses((status = 200, body = PlaylistDetail), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn detail(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>) -> ApiResult<Json<PlaylistDetail>> {
    let playlist = summary(&s.pool, me.id, id).await?;
    let rows = sqlx::query!("SELECT id, track_id, added_at FROM playlist_items WHERE playlist_id = $1 ORDER BY position, id", id)
        .fetch_all(&s.pool)
        .await?;
    let mut track_ids: Vec<i64> = rows.iter().map(|r| r.track_id).collect();
    track_ids.sort_unstable();
    track_ids.dedup();
    let tracks: std::collections::HashMap<i64, Track> = track_details(&s.pool, &track_ids).await?.into_iter().map(|t| (t.id, t)).collect();
    let items = rows
        .into_iter()
        .filter_map(|r| tracks.get(&r.track_id).map(|t| PlaylistItem { item_id: r.id, added_at: r.added_at, track: t.clone() }))
        .collect();
    Ok(Json(PlaylistDetail { playlist, items }))
}

/// Átnevezés, leírás.
#[utoipa::path(patch, path = "/api/playlists/{id}", tag = "Listák", operation_id = "update_playlist", request_body = PlaylistUpdate,
    params(("id" = i64, Path, description = "A lista azonosítója")),
    responses((status = 200, body = PlaylistSummary), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn update(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>, Json(body): Json<PlaylistUpdate>) -> ApiResult<Json<PlaylistSummary>> {
    let name = body.name.as_deref().map(clean_name).transpose()?;
    let description = body.description.as_deref().map(|d| clean_description(Some(d))).transpose()?;
    let updated = sqlx::query!(
        "UPDATE playlists SET name = COALESCE($3, name), name_key = COALESCE($4, name_key),
                description = CASE WHEN $5 THEN $6 ELSE description END, updated_at = now()
         WHERE id = $1 AND user_id = $2",
        id,
        me.id,
        name.as_ref().map(|n| n.0.clone()),
        name.as_ref().map(|n| n.1.clone()),
        description.is_some(),
        description.flatten(),
    )
    .execute(&s.pool)
    .await
    .map_err(|e| if unique_violation(&e) { name_taken() } else { e.into() })?
    .rows_affected();
    if updated == 0 {
        return Err(ApiError::not_found("lista"));
    }
    Ok(Json(summary(&s.pool, me.id, id).await?))
}

/// A lista törlése (a számok a zenetárban maradnak).
#[utoipa::path(delete, path = "/api/playlists/{id}", tag = "Listák", operation_id = "delete_playlist",
    params(("id" = i64, Path, description = "A lista azonosítója")),
    responses((status = 204), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn delete(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let deleted = sqlx::query!("DELETE FROM playlists WHERE id = $1 AND user_id = $2", id, me.id).execute(&s.pool).await?.rows_affected();
    if deleted == 0 {
        return Err(ApiError::not_found("lista"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Számok hozzáadása (alapból a lista végére).
#[utoipa::path(post, path = "/api/playlists/{id}/items", tag = "Listák", operation_id = "add_playlist_items", request_body = PlaylistAdd,
    params(("id" = i64, Path, description = "A lista azonosítója")),
    responses((status = 200, body = PlaylistSummary), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn add_items(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>, Json(body): Json<PlaylistAdd>) -> ApiResult<Json<PlaylistSummary>> {
    let mut tx = s.pool.begin().await?;
    lock(&mut tx, me.id, id).await?;
    insert_tracks(&mut tx, id, &body.track_ids, body.position).await?;
    touch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(summary(&s.pool, me.id, id).await?))
}

/// Egy tétel áthelyezése (húzás).
#[utoipa::path(post, path = "/api/playlists/{id}/items/{item}/move", tag = "Listák", operation_id = "move_playlist_item", request_body = PlaylistMove,
    params(("id" = i64, Path, description = "A lista azonosítója"), ("item" = i64, Path, description = "A tétel azonosítója (`itemId`)")),
    responses((status = 204), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn move_item(
    State(s): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path((id, item)): Path<(i64, i64)>,
    Json(body): Json<PlaylistMove>,
) -> ApiResult<StatusCode> {
    let mut tx = s.pool.begin().await?;
    lock(&mut tx, me.id, id).await?;
    let mut order = item_ids(&mut tx, id).await?;
    let from = order.iter().position(|i| *i == item).ok_or_else(|| ApiError::not_found("tétel a listán"))?;
    order.remove(from);
    let to = usize::try_from(body.position.max(0)).unwrap_or(usize::MAX).min(order.len());
    order.insert(to, item);
    renumber(&mut tx, &order).await?;
    touch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Egy tétel eltávolítása a listáról.
#[utoipa::path(delete, path = "/api/playlists/{id}/items/{item}", tag = "Listák", operation_id = "remove_playlist_item",
    params(("id" = i64, Path, description = "A lista azonosítója"), ("item" = i64, Path, description = "A tétel azonosítója (`itemId`)")),
    responses((status = 204), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn remove_item(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path((id, item)): Path<(i64, i64)>) -> ApiResult<StatusCode> {
    let mut tx = s.pool.begin().await?;
    lock(&mut tx, me.id, id).await?;
    let deleted = sqlx::query!("DELETE FROM playlist_items WHERE id = $1 AND playlist_id = $2", item, id).execute(&mut *tx).await?.rows_affected();
    if deleted == 0 {
        return Err(ApiError::not_found("tétel a listán"));
    }
    touch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(clean_name("  Hi-Res   esti  válogatás ").unwrap(), ("Hi-Res esti válogatás".into(), "hires esti valogatas".into()));
        assert_eq!(clean_name("!!!").unwrap(), ("!!!".into(), "!!!".into()));
        assert!(clean_name("   ").is_err());
        assert!(clean_name(&"x".repeat(101)).is_err());
        assert_eq!(clean_description(Some("  ")).unwrap(), None);
        assert!(clean_description(Some(&"x".repeat(1001))).is_err());
    }
}
