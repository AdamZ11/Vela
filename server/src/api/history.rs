//! Lejátszási előzmények és a kezdőlap adatai.

use axum::Json;
use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::AppState;
use super::account::CurrentUser;
use super::error::{ApiError, ApiResult, ErrorBody};
use super::library::{AlbumSummary, Track, album_summaries, track_details};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlayReport {
    pub track_id: i64,
    /// Ennyit hallgatott meg belőle (ms).
    pub played_ms: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Play {
    pub played_at: DateTime<Utc>,
    pub played_ms: Option<i64>,
    /// Melyik eszközön szólt.
    pub device_name: Option<String>,
    pub track: Track,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HistoryQuery {
    /// 1–200, alapból 50.
    pub limit: Option<i64>,
}

/// Hol tart a felhasználó: a legutóbb szólt szám és az albuma.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContinueListening {
    pub album: AlbumSummary,
    /// A legutóbb meghallgatott szám.
    pub track: Track,
    /// A szám helye az album (verzió) számai között, 1-től.
    pub position: u32,
    /// Az utána következő szám, ha van (innen folytatható).
    pub next_track_id: Option<i64>,
    pub played_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Home {
    pub continue_listening: Option<ContinueListening>,
    pub recently_added: Vec<AlbumSummary>,
    /// A legutóbb hallgatott albumok (a legutóbbi lejátszás szerint).
    pub recently_played: Vec<AlbumSummary>,
}

/// Egy lejátszás jelentése (az app akkor küldi, ha a számot nagyrészt meghallgatták).
#[utoipa::path(post, path = "/api/plays", tag = "Előzmények", operation_id = "report_play", request_body = PlayReport,
    responses((status = 204), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn report(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Json(body): Json<PlayReport>) -> ApiResult<StatusCode> {
    let inserted = sqlx::query!(
        "INSERT INTO plays (user_id, track_id, played_ms, device_name)
         SELECT $1, t.id, $3, (SELECT device_name FROM sessions WHERE id = $4) FROM tracks t WHERE t.id = $2",
        me.id,
        body.track_id,
        body.played_ms.map(|ms| ms.max(0)),
        me.session_id
    )
    .execute(&s.pool)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Err(ApiError::not_found("szám"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A legutóbbi lejátszások, a legfrissebbel kezdve.
#[utoipa::path(get, path = "/api/history", tag = "Előzmények", operation_id = "list_history", params(HistoryQuery),
    responses((status = 200, body = Vec<Play>)), security(("token" = []), ("cookie" = [])))]
pub async fn list(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Query(q): Query<HistoryQuery>) -> ApiResult<Json<Vec<Play>>> {
    let rows = sqlx::query!(
        "SELECT track_id, played_at, played_ms, device_name FROM plays WHERE user_id = $1 ORDER BY played_at DESC, id DESC LIMIT $2",
        me.id,
        q.limit.unwrap_or(50).clamp(1, 200)
    )
    .fetch_all(&s.pool)
    .await?;
    let mut ids: Vec<i64> = rows.iter().map(|r| r.track_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let tracks: std::collections::HashMap<i64, Track> = track_details(&s.pool, &ids).await?.into_iter().map(|t| (t.id, t)).collect();
    Ok(Json(
        rows.into_iter()
            .filter_map(|r| {
                tracks.get(&r.track_id).map(|t| Play { played_at: r.played_at, played_ms: r.played_ms, device_name: r.device_name, track: t.clone() })
            })
            .collect(),
    ))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HomeQuery {
    /// Soronként ennyi album (1–50, alapból 12).
    pub limit: Option<i64>,
}

/// A kezdőlap: folytatás, nemrég hozzáadott és nemrég hallgatott albumok.
#[utoipa::path(get, path = "/api/home", tag = "Előzmények", operation_id = "home", params(HomeQuery),
    responses((status = 200, body = Home)), security(("token" = []), ("cookie" = [])))]
pub async fn home(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Query(q): Query<HomeQuery>) -> ApiResult<Json<Home>> {
    let n = q.limit.unwrap_or(12).clamp(1, 50);
    let added = sqlx::query_scalar!(r#"SELECT id AS "id!" FROM album_overview ORDER BY created_at DESC, id DESC LIMIT $1"#, n)
        .fetch_all(&s.pool)
        .await?;
    let played = sqlx::query_scalar!(
        r#"SELECT v.album_id AS "id!" FROM plays p
           JOIN tracks t ON t.id = p.track_id JOIN album_versions v ON v.id = t.version_id
           WHERE p.user_id = $1
           GROUP BY v.album_id ORDER BY max(p.played_at) DESC LIMIT $2"#,
        me.id,
        n
    )
    .fetch_all(&s.pool)
    .await?;
    let last = sqlx::query!(
        "SELECT p.track_id, p.played_at, t.version_id, v.album_id FROM plays p
         JOIN tracks t ON t.id = p.track_id JOIN album_versions v ON v.id = t.version_id
         WHERE p.user_id = $1 ORDER BY p.played_at DESC, p.id DESC LIMIT 1",
        me.id
    )
    .fetch_optional(&s.pool)
    .await?;
    let continue_listening = match last {
        None => None,
        Some(last) => {
            let order = sqlx::query_scalar!(
                "SELECT id FROM tracks WHERE version_id = $1 ORDER BY disc_no NULLS FIRST, track_no NULLS LAST, path",
                last.version_id
            )
            .fetch_all(&s.pool)
            .await?;
            let index = order.iter().position(|id| *id == last.track_id).unwrap_or(0);
            let album = album_summaries(&s.pool, &[last.album_id]).await?.pop();
            let track = track_details(&s.pool, &[last.track_id]).await?.pop();
            album.zip(track).map(|(album, track)| ContinueListening {
                album,
                track,
                position: u32::try_from(index + 1).unwrap_or(u32::MAX),
                next_track_id: order.get(index + 1).copied(),
                played_at: last.played_at,
            })
        }
    };
    Ok(Json(Home {
        continue_listening,
        recently_added: album_summaries(&s.pool, &added).await?,
        recently_played: album_summaries(&s.pool, &played).await?,
    }))
}
