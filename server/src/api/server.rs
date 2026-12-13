//! A szerver állapota.

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;

use super::AppState;
use super::error::ApiResult;

#[derive(Debug, Serialize, ToSchema)]
pub struct Health {
    /// Mindig `ok`, ha a szerver válaszol.
    pub status: String,
    pub version: String,
    /// A szerver neve (`VELA_NAME`), a belépőképernyőkhöz.
    pub name: String,
}

/// Él-e a szerver (token nélkül hívható).
#[utoipa::path(get, path = "/api/health", tag = "Szerver", responses((status = 200, body = Health)))]
pub async fn health(State(s): State<AppState>) -> Json<Health> {
    Json(Health { status: "ok".into(), version: env!("CARGO_PKG_VERSION").into(), name: s.name.to_string() })
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStats {
    /// Albumelőadók.
    pub artists: i64,
    pub albums: i64,
    pub versions: i64,
    pub tracks: i64,
    pub total_bytes: i64,
    pub duration_ms: i64,
}

/// Hány szám van egy minőségi osztályban.
#[derive(Debug, Serialize, ToSchema)]
pub struct QualityShare {
    /// `hires` | `cd` | `dsd`
    pub quality: String,
    pub tracks: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    /// A szerver neve (`VELA_NAME`).
    pub name: String,
    pub version: String,
    pub uptime_secs: u64,
    pub library: LibraryStats,
    /// A számok megoszlása minőség szerint, a leggyakoribbal kezdve.
    pub qualities: Vec<QualityShare>,
}

/// A szerver adatai és a zenetár számai (az admin áttekintő oldalához).
#[utoipa::path(get, path = "/api/server", tag = "Szerver",
    responses((status = 200, body = ServerInfo)), security(("token" = []), ("cookie" = [])))]
pub async fn info(State(s): State<AppState>) -> ApiResult<Json<ServerInfo>> {
    let r = sqlx::query!(
        r#"SELECT (SELECT count(DISTINCT artist_id) FROM album_versions) AS "artists!",
                  (SELECT count(*) FROM albums) AS "albums!",
                  (SELECT count(*) FROM album_versions) AS "versions!",
                  (SELECT count(*) FROM tracks) AS "tracks!",
                  (SELECT COALESCE(sum(total_bytes), 0)::bigint FROM album_versions) AS "total_bytes!",
                  (SELECT COALESCE(sum(duration_ms), 0)::bigint FROM album_versions) AS "duration_ms!""#
    )
    .fetch_one(&s.pool)
    .await?;
    let qualities = sqlx::query_as!(QualityShare, r#"SELECT quality, count(*) AS "tracks!" FROM tracks GROUP BY quality ORDER BY 2 DESC, 1"#)
        .fetch_all(&s.pool)
        .await?;
    Ok(Json(ServerInfo {
        name: s.name.to_string(),
        qualities,
        version: env!("CARGO_PKG_VERSION").into(),
        uptime_secs: s.started.elapsed().as_secs(),
        library: LibraryStats {
            artists: r.artists,
            albums: r.albums,
            versions: r.versions,
            tracks: r.tracks,
            total_bytes: r.total_bytes,
            duration_ms: r.duration_ms,
        },
    }))
}
