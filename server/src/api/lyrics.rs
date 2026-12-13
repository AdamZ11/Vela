//! Dalszöveg egy számhoz: helyi (`.lrc`, címke), vagy ha az admin engedélyezi, az LRCLIB-ről.

use std::path::PathBuf;

use axum::Json;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::lyrics::{self, Found, Lyrics};
use crate::scan::group::{UNKNOWN_ARTIST, VARIOUS_ARTISTS};
use crate::settings;

/// Ennyi idő után kérdezi újra az LRCLIB-et egy olyan számról, amihez legutóbb nem talált szöveget.
const RETRY_NOT_FOUND_DAYS: i32 = 30;

fn no_lyrics() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "no_lyrics", "Ehhez a számhoz nincs dalszöveg.")
}

/// A szám dalszövege.
///
/// Sorrend: a szám melletti `.lrc` fájl, a fájl címkéje, végül (ha a beállításokban be van
/// kapcsolva) az LRCLIB. Az online eredményt a szerver megjegyzi. 404 `no_lyrics`, ha nincs.
#[utoipa::path(get, path = "/api/tracks/{id}/lyrics", tag = "Zenetár",
    params(("id" = i64, Path, description = "A szám azonosítója")),
    responses((status = 200, body = Lyrics), (status = 404, body = ErrorBody, description = "Nincs ilyen szám (`not_found`) vagy nincs dalszöveg (`no_lyrics`)")),
    security(("token" = []), ("cookie" = [])))]
pub async fn track_lyrics(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<Json<Lyrics>> {
    let t = sqlx::query!(
        r#"SELECT t.path, t.title, t.artist, t.duration_ms, v.title AS album, a.name AS album_artist
           FROM tracks t JOIN album_versions v ON v.id = t.version_id JOIN artists a ON a.id = v.artist_id
           WHERE t.id = $1"#,
        id
    )
    .fetch_optional(&s.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("szám"))?;

    let path = PathBuf::from(&t.path);
    if let Some(found) = tokio::task::spawn_blocking(move || lyrics::local(&path)).await? {
        return Ok(Json(found));
    }
    if !settings::load(&s.pool).await?.online_lyrics {
        return Err(no_lyrics());
    }

    let cached = sqlx::query!(
        r#"SELECT found, synced, plain, instrumental, checked_at > now() - make_interval(days => $2) AS "fresh!"
           FROM track_lyrics WHERE track_id = $1"#,
        id,
        RETRY_NOT_FOUND_DAYS
    )
    .fetch_optional(&s.pool)
    .await?;
    if let Some(c) = cached {
        if c.found {
            let found = Found { synced: c.synced, plain: c.plain, instrumental: c.instrumental };
            return found.lyrics().map(Json).ok_or_else(no_lyrics);
        }
        if c.fresh {
            return Err(no_lyrics());
        }
    }

    let artist = t.artist.filter(|a| !a.trim().is_empty()).unwrap_or(t.album_artist);
    // Előadó nélkül (címkézetlen fájl) az LRCLIB csak találgatna: nem kérdezzük.
    if artist == UNKNOWN_ARTIST || artist == VARIOUS_ARTISTS || t.title.trim().is_empty() {
        return Err(no_lyrics());
    }
    let query = lyrics::Query {
        title: t.title,
        artist,
        album: Some(t.album),
        duration: t.duration_ms.and_then(|ms| u32::try_from((ms + 500) / 1000).ok()).filter(|d| *d > 0),
    };
    let client = s.lrclib.clone();
    let found = match tokio::task::spawn_blocking(move || client.find(&query)).await? {
        Ok(found) => found,
        Err(e) => {
            // Hálózati hiba: nem jegyezzük meg, legközelebb újra próbálja.
            tracing::warn!("dalszöveg ({id}): {e}");
            return Err(no_lyrics());
        }
    };
    let lyrics = found.as_ref().and_then(Found::lyrics);
    let f = found.unwrap_or_default();
    sqlx::query!(
        "INSERT INTO track_lyrics (track_id, found, synced, plain, instrumental) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (track_id) DO UPDATE SET found = EXCLUDED.found, synced = EXCLUDED.synced, plain = EXCLUDED.plain,
             instrumental = EXCLUDED.instrumental, checked_at = now()",
        id,
        lyrics.is_some(),
        f.synced,
        f.plain,
        f.instrumental
    )
    .execute(&s.pool)
    .await?;
    lyrics.map(Json).ok_or_else(no_lyrics)
}
