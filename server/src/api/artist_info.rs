//! Előadói adatok az internetről (MusicBrainz, Wikipédia): előadónként egyszer töltődnek le, ha
//! az admin bekapcsolta, aztán az adatbázisból jönnek.

use axum::Json;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::artist_info::{self, ArtistInfo, Found, Query};
use crate::scan::group::{UNKNOWN_ARTIST, VARIOUS_ARTISTS};
use crate::settings;

/// Ennyi idő után keres újra egy olyan előadót, akit legutóbb nem talált meg.
const RETRY_NOT_FOUND_DAYS: i32 = 90;

/// A forrásmegjelölés a leíráshoz (és a képhez).
pub const ATTRIBUTION: &str = "Leírás: Wikipédia (CC BY-SA)";
pub const ATTRIBUTION_WITH_IMAGE: &str = "Leírás: Wikipédia (CC BY-SA) · Kép: Wikimedia Commons";

fn no_info() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "no_artist_info", "Ehhez az előadóhoz nincs online adat.")
}

/// A tárolt adat: `Some(Some(_))` megvan, `Some(None)` nemrég kereste és nem találta,
/// `None` még nem kereste (vagy rég nem találta).
async fn stored(pool: &sqlx::PgPool, id: i64) -> sqlx::Result<Option<Option<ArtistInfo>>> {
    let row = sqlx::query!(
        r#"SELECT found, musicbrainz_id, kind, country, area, begin_year, end_year, genres, description, description_lang,
                  wikipedia_url, image, fetched_at > now() - make_interval(days => $2) AS "recent!"
           FROM artist_info WHERE artist_id = $1"#,
        id,
        RETRY_NOT_FOUND_DAYS
    )
    .fetch_optional(pool)
    .await?;
    let Some(r) = row else { return Ok(None) };
    if !r.found {
        return Ok(r.recent.then_some(None));
    }
    let attribution = r.description.as_ref().map(|_| if r.image.is_some() { ATTRIBUTION_WITH_IMAGE } else { ATTRIBUTION }.to_owned());
    Ok(Some(Some(ArtistInfo {
        musicbrainz_id: r.musicbrainz_id.unwrap_or_default(),
        kind: r.kind,
        country: r.country,
        area: r.area,
        begin_year: r.begin_year,
        end_year: r.end_year,
        genres: r.genres,
        description: r.description,
        description_lang: r.description_lang,
        wikipedia_url: r.wikipedia_url,
        image: r.image,
        attribution,
    })))
}

/// Az előadó adatai az internetről: ország, alakulás éve, műfajok (MusicBrainz), rövid leírás
/// és kép (Wikipédia, magyarul, ha van). Ha még nincs letöltve és a beállításokban be van
/// kapcsolva (`onlineArtistInfo`), a szerver most tölti le (néhány másodperc), és megjegyzi.
/// 404 `no_artist_info`, ha nincs adat (nincs találat, vagy ki van kapcsolva).
#[utoipa::path(get, path = "/api/artists/{id}/info", tag = "Zenetár", operation_id = "artist_info",
    params(("id" = i64, Path, description = "Az előadó azonosítója")),
    responses((status = 200, body = ArtistInfo),
        (status = 404, body = ErrorBody, description = "Nincs ilyen előadó (`not_found`) vagy nincs adat (`no_artist_info`)"),
        (status = 502, body = ErrorBody, description = "A MusicBrainz vagy a Wikipédia most nem érhető el")),
    security(("token" = []), ("cookie" = [])))]
pub async fn artist_info(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<Json<ArtistInfo>> {
    let name = sqlx::query_scalar!("SELECT name FROM artists WHERE id = $1", id).fetch_optional(&s.pool).await?.ok_or_else(|| ApiError::not_found("előadó"))?;
    if let Some(known) = stored(&s.pool, id).await? {
        return known.map(Json).ok_or_else(no_info);
    }
    if !settings::load(&s.pool).await?.online_artist_info || name == UNKNOWN_ARTIST || name == VARIOUS_ARTISTS {
        return Err(no_info());
    }
    // Külön feladatban fut: ha az app közben bezárja a kártyát (és a kérést), a letöltött adat
    // akkor is elmentődik.
    let task = tokio::spawn(fetch(s.clone(), id, name));
    task.await??;
    stored(&s.pool, id).await?.flatten().map(Json).ok_or_else(no_info)
}

/// Letölti és elmenti az előadó adatait (egyszerre egy előadóét).
async fn fetch(s: AppState, id: i64, name: String) -> ApiResult<()> {
    let _turn = s.artist_info_lock.lock().await;
    // Amíg a sorára várt, egy másik kérés letölthette.
    if stored(&s.pool, id).await?.is_some() {
        return Ok(());
    }
    let release_ids = sqlx::query_scalar!(
        r#"SELECT DISTINCT musicbrainz_release_id AS "id!" FROM album_versions WHERE artist_id = $1 AND musicbrainz_release_id IS NOT NULL"#,
        id
    )
    .fetch_all(&s.pool)
    .await?;
    let album_titles = sqlx::query_scalar!(r#"SELECT title AS "title!" FROM album_overview WHERE artist_id = $1 ORDER BY track_count DESC, id LIMIT 3"#, id)
        .fetch_all(&s.pool)
        .await?;
    let q = Query { name, release_ids, album_titles };
    let (mb, wiki, covers) = (s.musicbrainz.clone(), s.wiki.clone(), s.covers.clone());
    let found = tokio::task::spawn_blocking(move || {
        let found = artist_info::lookup(&mb, &wiki, &q)?;
        // A kép a borítótárba kerül; ha nem sikerül, kép nélkül marad.
        let image = found.as_ref().and_then(|f| f.image.as_deref()).and_then(|img| covers.save(img).ok());
        Ok::<_, String>(found.map(|f| (f, image)))
    })
    .await?
    .map_err(|e| {
        tracing::warn!(error = %e, "előadói adatok: nem sikerült letölteni");
        ApiError::new(StatusCode::BAD_GATEWAY, "artist_info_unavailable", "A MusicBrainz vagy a Wikipédia most nem érhető el.")
    })?;
    save(&s.pool, id, found.as_ref()).await?;
    Ok(())
}

async fn save(pool: &sqlx::PgPool, id: i64, found: Option<&(Found, Option<String>)>) -> sqlx::Result<()> {
    let (f, image) = match found {
        Some((f, image)) => (Some(f), image.clone()),
        None => (None, None),
    };
    sqlx::query!(
        "INSERT INTO artist_info (artist_id, found, musicbrainz_id, kind, country, area, begin_year, end_year, genres, description,
                                  description_lang, wikipedia_url, image, fetched_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, now())
         ON CONFLICT (artist_id) DO UPDATE SET found = EXCLUDED.found, musicbrainz_id = EXCLUDED.musicbrainz_id, kind = EXCLUDED.kind,
             country = EXCLUDED.country, area = EXCLUDED.area, begin_year = EXCLUDED.begin_year, end_year = EXCLUDED.end_year,
             genres = EXCLUDED.genres, description = EXCLUDED.description, description_lang = EXCLUDED.description_lang,
             wikipedia_url = EXCLUDED.wikipedia_url, image = EXCLUDED.image, fetched_at = now()",
        id,
        f.is_some(),
        f.map(|f| f.musicbrainz_id.clone()),
        f.and_then(|f| f.kind.clone()),
        f.and_then(|f| f.country.clone()),
        f.and_then(|f| f.area.clone()),
        f.and_then(|f| f.begin_year),
        f.and_then(|f| f.end_year),
        &f.map(|f| f.genres.clone()).unwrap_or_default(),
        f.and_then(|f| f.description.clone()),
        f.and_then(|f| f.description_lang.clone()),
        f.and_then(|f| f.wikipedia_url.clone()),
        image,
    )
    .execute(pool)
    .await?;
    Ok(())
}
