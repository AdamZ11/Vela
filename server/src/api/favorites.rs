//! Kedvencek: számok („Kedvenc dalok”) és albumok, felhasználónként.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::AppState;
use super::account::CurrentUser;
use super::error::{ApiError, ApiResult, ErrorBody};
use super::library::{AlbumPage, DEFAULT_LIMIT, MAX_LIMIT, TrackPage, album_summaries, track_details};

/// A kedvencek azonosítói: az appok ebből jelölik a szíveket a listákban.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteIds {
    pub tracks: Vec<i64>,
    pub albums: Vec<i64>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// 1–500, alapból 50.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

impl PageQuery {
    pub fn limit(&self) -> i64 {
        self.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
    }

    pub fn offset(&self) -> i64 {
        self.offset.unwrap_or(0).max(0)
    }
}

/// A saját kedvencek azonosítói.
#[utoipa::path(get, path = "/api/favorites", tag = "Kedvencek", operation_id = "favorite_ids",
    responses((status = 200, body = FavoriteIds)), security(("token" = []), ("cookie" = [])))]
pub async fn ids(State(s): State<AppState>, Extension(me): Extension<CurrentUser>) -> ApiResult<Json<FavoriteIds>> {
    let tracks = sqlx::query_scalar!("SELECT track_id FROM favorite_tracks WHERE user_id = $1 ORDER BY created_at DESC, track_id", me.id)
        .fetch_all(&s.pool)
        .await?;
    let albums = sqlx::query_scalar!("SELECT album_id FROM favorite_albums WHERE user_id = $1 ORDER BY created_at DESC, album_id", me.id)
        .fetch_all(&s.pool)
        .await?;
    Ok(Json(FavoriteIds { tracks, albums }))
}

/// A kedvenc számok, a legutóbb jelölttel kezdve.
#[utoipa::path(get, path = "/api/favorites/tracks", tag = "Kedvencek", operation_id = "favorite_tracks", params(PageQuery),
    responses((status = 200, body = TrackPage)), security(("token" = []), ("cookie" = [])))]
pub async fn tracks(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Query(q): Query<PageQuery>) -> ApiResult<Json<TrackPage>> {
    let total = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM favorite_tracks WHERE user_id = $1"#, me.id).fetch_one(&s.pool).await?;
    let ids = sqlx::query_scalar!(
        "SELECT track_id FROM favorite_tracks WHERE user_id = $1 ORDER BY created_at DESC, track_id LIMIT $2 OFFSET $3",
        me.id,
        q.limit(),
        q.offset()
    )
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(TrackPage { items: track_details(&s.pool, &ids).await?, total }))
}

/// A kedvenc albumok, a legutóbb jelölttel kezdve.
#[utoipa::path(get, path = "/api/favorites/albums", tag = "Kedvencek", operation_id = "favorite_albums", params(PageQuery),
    responses((status = 200, body = AlbumPage)), security(("token" = []), ("cookie" = [])))]
pub async fn albums(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Query(q): Query<PageQuery>) -> ApiResult<Json<AlbumPage>> {
    let total = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM favorite_albums WHERE user_id = $1"#, me.id).fetch_one(&s.pool).await?;
    let ids = sqlx::query_scalar!(
        "SELECT album_id FROM favorite_albums WHERE user_id = $1 ORDER BY created_at DESC, album_id LIMIT $2 OFFSET $3",
        me.id,
        q.limit(),
        q.offset()
    )
    .fetch_all(&s.pool)
    .await?;
    Ok(Json(AlbumPage { items: album_summaries(&s.pool, &ids).await?, total }))
}

/// Szám kedvencnek jelölése (ha már az, nem változik semmi).
#[utoipa::path(put, path = "/api/favorites/tracks/{id}", tag = "Kedvencek", operation_id = "add_favorite_track",
    params(("id" = i64, Path, description = "A szám azonosítója")),
    responses((status = 204), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn add_track(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let inserted = sqlx::query!(
        "INSERT INTO favorite_tracks (user_id, track_id) SELECT $1, id FROM tracks WHERE id = $2 ON CONFLICT DO NOTHING",
        me.id,
        id
    )
    .execute(&s.pool)
    .await?
    .rows_affected();
    if inserted == 0 && !sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM tracks WHERE id = $1) AS "e!""#, id).fetch_one(&s.pool).await? {
        return Err(ApiError::not_found("szám"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A szám kikerül a kedvencek közül.
#[utoipa::path(delete, path = "/api/favorites/tracks/{id}", tag = "Kedvencek", operation_id = "remove_favorite_track",
    params(("id" = i64, Path, description = "A szám azonosítója")),
    responses((status = 204)), security(("token" = []), ("cookie" = [])))]
pub async fn remove_track(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    sqlx::query!("DELETE FROM favorite_tracks WHERE user_id = $1 AND track_id = $2", me.id, id).execute(&s.pool).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Album kedvencnek jelölése.
#[utoipa::path(put, path = "/api/favorites/albums/{id}", tag = "Kedvencek", operation_id = "add_favorite_album",
    params(("id" = i64, Path, description = "Az album azonosítója")),
    responses((status = 204), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn add_album(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let inserted = sqlx::query!(
        "INSERT INTO favorite_albums (user_id, album_id) SELECT $1, id FROM albums WHERE id = $2 ON CONFLICT DO NOTHING",
        me.id,
        id
    )
    .execute(&s.pool)
    .await?
    .rows_affected();
    if inserted == 0 && !sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM albums WHERE id = $1) AS "e!""#, id).fetch_one(&s.pool).await? {
        return Err(ApiError::not_found("album"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Az album kikerül a kedvencek közül.
#[utoipa::path(delete, path = "/api/favorites/albums/{id}", tag = "Kedvencek", operation_id = "remove_favorite_album",
    params(("id" = i64, Path, description = "Az album azonosítója")),
    responses((status = 204)), security(("token" = []), ("cookie" = [])))]
pub async fn remove_album(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    sqlx::query!("DELETE FROM favorite_albums WHERE user_id = $1 AND album_id = $2", me.id, id).execute(&s.pool).await?;
    Ok(StatusCode::NO_CONTENT)
}
