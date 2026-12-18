//! Ajánló: felfedezés (napi mixek, „Mert sokat hallgattad…”, ritkán hallgatott kincsek),
//! végtelen rádió, automatikus folytatás, hasonló számok, hangulat-mix és visszajelzés.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use chrono::Local;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::AppState;
use super::account::CurrentUser;
use super::error::{ApiError, ApiResult, ErrorBody};
use super::library::{AlbumSummary, Track, album_summaries, track_details};
use crate::recommend::{self as rec, Candidate, Mood, Pick, Prefs, Reference, Rng};
use crate::settings;

/// Egy javasolt szám.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub track: Track,
    /// Miért javasoljuk (az appok fordítják le): `seed` (ebből indult), `tempo` (hasonló
    /// tempó), `key` (illő hangnem), `mood:calm|energy|focus|evening` (azonos hangulat),
    /// `favorite` (kedvenc), `often` (gyakran hallgatod), `rare` (ritkán hallott), `similar`.
    pub reasons: Vec<String>,
    pub bpm: Option<f32>,
    /// A hangnem Camelot-jelölése, pl. `8A`.
    pub camelot: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionList {
    pub tracks: Vec<Suggestion>,
}

async fn to_suggestions(pool: &sqlx::PgPool, items: Vec<(Candidate, Vec<String>)>) -> sqlx::Result<Vec<Suggestion>> {
    let ids: Vec<i64> = items.iter().map(|(c, _)| c.track_id).collect();
    let tracks: HashMap<i64, Track> = track_details(pool, &ids).await?.into_iter().map(|t| (t.id, t)).collect();
    Ok(items
        .into_iter()
        .filter_map(|(c, reasons)| tracks.get(&c.track_id).cloned().map(|track| Suggestion { track, reasons, bpm: c.bpm, camelot: c.camelot }))
        .collect())
}

fn limit(v: Option<u32>, default: u32, max: u32) -> usize {
    v.unwrap_or(default).clamp(1, max) as usize
}

async fn prefs(s: &AppState) -> ApiResult<Prefs> {
    Ok(Prefs::from_settings(&settings::load(&s.pool).await?))
}

fn not_analyzed() -> ApiError {
    ApiError::conflict("not_analyzed", "Ez még nincs elemezve, ezért nincs mihez hasonlót keresni. Az elemzés után próbáld újra.")
}

/// A kiindulás (súlyozott számok) irányában a legjobb `n` jelölt.
#[allow(clippy::too_many_arguments)]
async fn similar_picks(
    s: &AppState,
    user_id: i64,
    seeds: &[(i64, f32)],
    reference: &Reference,
    exclude: &[i64],
    recent_artists: &[String],
    after_album: Option<i64>,
    n: usize,
    prefs: &Prefs,
    temperature: f32,
) -> ApiResult<Vec<Pick>> {
    let ids: Vec<i64> = seeds.iter().map(|(id, _)| *id).collect();
    let emb = rec::embeddings(&s.pool, &ids).await?;
    let vectors: Vec<(Vec<f32>, f32)> = seeds.iter().filter_map(|(id, w)| emb.get(id).map(|v| (v.clone(), *w))).collect();
    let direction = rec::centroid(&vectors).ok_or_else(not_analyzed)?;
    let cands = rec::near(&s.pool, user_id, &rec::vector_text(&direction), 400, exclude, true).await?;
    let sims = rec::normalized_similarity(&cands);
    let scored = cands
        .into_iter()
        .zip(sims)
        .map(|(c, sim)| {
            let score = rec::score(&c, reference, prefs, sim);
            (c, score)
        })
        .collect();
    Ok(rec::pick(scored, n, temperature, prefs.artist_window, recent_artists, after_album, &mut Rng::random()))
}

fn with_reasons(picks: Vec<Pick>, reference: &Reference, prefs: &Prefs) -> Vec<(Candidate, Vec<String>)> {
    picks
        .into_iter()
        .map(|p| {
            let reasons = rec::reasons(&p.candidate, reference, prefs);
            (p.candidate, reasons)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Automatikus folytatás, rádió, hasonló számok

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContinueRequest {
    /// Az utoljára szólt (vagy a sor végén álló) számok időrendben; az utolsó öt számít, a
    /// legutolsó a legjobban.
    pub recent: Vec<i64>,
    /// Ezek ne jöjjenek (például ami már a sorban van).
    #[serde(default)]
    pub exclude: Vec<i64>,
    /// 1–50, alapból 10.
    pub limit: Option<u32>,
}

/// Automatikus folytatás: hasonló számok a sor végére. Kimarad, ami az utóbbi 6 órában szólt,
/// és amit a felhasználó „Ne javasold”-nak jelölt.
#[utoipa::path(post, path = "/api/recommendations/continue", tag = "Ajánló", operation_id = "continue_queue", request_body = ContinueRequest,
    responses((status = 200, body = SuggestionList), (status = 400, body = ErrorBody), (status = 409, description = "A kiinduló számok még nincsenek elemezve (`not_analyzed`).", body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn continue_queue(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Json(req): Json<ContinueRequest>) -> ApiResult<Json<SuggestionList>> {
    let recent: Vec<i64> = req.recent.iter().rev().take(5).rev().copied().collect();
    let Some(&last) = recent.last() else {
        return Err(ApiError::bad_request("no_seed", "Add meg, mi szólt utoljára."));
    };
    let prefs = prefs(&s).await?;
    let infos = rec::candidates_of(&s.pool, me.id, &req.recent).await?;
    let reference = infos.iter().find(|c| c.track_id == last).map(Reference::of).unwrap_or_default();
    let artists: Vec<String> = infos.iter().map(|c| c.artist.clone()).collect();
    let seeds: Vec<(i64, f32)> = recent.iter().enumerate().map(|(i, id)| (*id, 1.0 + i as f32)).collect();
    let mut exclude = req.exclude.clone();
    exclude.extend(&req.recent);
    let n = limit(req.limit, 10, 50);
    let after_album = infos.iter().find(|c| c.track_id == last).map(|c| c.album_id);
    let picks = similar_picks(&s, me.id, &seeds, &reference, &exclude, &artists, after_album, n, &prefs, prefs.temperature()).await?;
    Ok(Json(SuggestionList { tracks: to_suggestions(&s.pool, with_reasons(picks, &reference, &prefs)).await? }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RadioRequest {
    /// Egy számból indul (közülük pontosan egy kell).
    pub track_id: Option<i64>,
    pub album_id: Option<i64>,
    pub artist_id: Option<i64>,
    /// Ezek ne jöjjenek.
    #[serde(default)]
    pub exclude: Vec<i64>,
    /// 1–100, alapból 25.
    pub limit: Option<u32>,
}

/// Végtelen rádió egy számból, albumból vagy előadóból. Az első szám a kiindulás (`seed`):
/// a szám maga, vagy az albumnak, előadónak a felhasználó által legtöbbet hallgatott száma. A
/// folytatás a `/api/recommendations/continue`.
#[utoipa::path(post, path = "/api/radio", tag = "Ajánló", operation_id = "start_radio", request_body = RadioRequest,
    responses((status = 200, body = SuggestionList), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody),
        (status = 409, description = "A kiindulás még nincs elemezve (`not_analyzed`).", body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn radio(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Json(req): Json<RadioRequest>) -> ApiResult<Json<SuggestionList>> {
    let seed_ids: Vec<i64> = match (req.track_id, req.album_id, req.artist_id) {
        (Some(id), None, None) => vec![id],
        (None, Some(id), None) => {
            sqlx::query_scalar!(
                r#"SELECT t.id FROM tracks t JOIN album_overview o ON o.best_version_id = t.version_id
                   WHERE o.id = $1 ORDER BY t.disc_no NULLS FIRST, t.track_no NULLS LAST, t.path"#,
                id
            )
            .fetch_all(&s.pool)
            .await?
        }
        (None, None, Some(id)) => {
            sqlx::query_scalar!(
                r#"SELECT t.id FROM tracks t
                   JOIN album_versions v ON v.id = t.version_id
                   JOIN album_overview o ON o.id = v.album_id AND o.best_version_id = v.id
                   WHERE t.artist_id = $1 OR o.artist_id = $1
                   ORDER BY t.id LIMIT 300"#,
                id
            )
            .fetch_all(&s.pool)
            .await?
        }
        _ => return Err(ApiError::bad_request("invalid_seed", "A rádió egy számból, albumból vagy előadóból indul (pontosan egyet adj meg).")),
    };
    let infos = rec::candidates_of(&s.pool, me.id, &seed_ids).await?;
    if infos.is_empty() {
        return Err(ApiError::not_found(if req.track_id.is_some() {
            "szám"
        } else if req.album_id.is_some() {
            "album"
        } else {
            "előadó"
        }));
    }
    // Albumnál és előadónál a legtöbbet hallgatott elemzett szám indít (egyenlőségnél véletlen).
    let mut rng = Rng::random();
    let first = infos
        .iter()
        .filter(|c| req.track_id.is_some() || c.energy.is_some())
        .max_by(|a, b| a.plays.cmp(&b.plays).then_with(|| rng.unit().total_cmp(&0.5)))
        .cloned()
        .ok_or_else(not_analyzed)?;
    let prefs = prefs(&s).await?;
    let reference = Reference::of(&first);
    let seeds: Vec<(i64, f32)> = if req.track_id.is_some() { vec![(first.track_id, 1.0)] } else { infos.iter().map(|c| (c.track_id, 1.0)).collect() };
    let mut exclude = req.exclude.clone();
    exclude.push(first.track_id);
    if req.album_id.is_some() {
        exclude.extend(&seed_ids);
    }
    let n = limit(req.limit, 25, 100);
    let picks = similar_picks(&s, me.id, &seeds, &reference, &exclude, std::slice::from_ref(&first.artist), Some(first.album_id), n.saturating_sub(1).max(1), &prefs, prefs.temperature()).await?;
    let mut items = vec![(first, vec!["seed".to_owned()])];
    items.extend(with_reasons(picks, &reference, &prefs));
    Ok(Json(SuggestionList { tracks: to_suggestions(&s.pool, items).await? }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SimilarQuery {
    /// 1–50, alapból 20.
    pub limit: Option<u32>,
}

/// A számhoz leginkább hasonló számok (a legjobb illeszkedés szerint, véletlen nélkül).
#[utoipa::path(get, path = "/api/tracks/{id}/similar", tag = "Ajánló", operation_id = "similar_tracks", params(("id" = i64, Path), SimilarQuery),
    responses((status = 200, body = SuggestionList), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn similar(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>, Query(q): Query<SimilarQuery>) -> ApiResult<Json<SuggestionList>> {
    let seed = rec::candidates_of(&s.pool, me.id, &[id]).await?.pop().ok_or_else(|| ApiError::not_found("szám"))?;
    let prefs = prefs(&s).await?;
    let reference = Reference::of(&seed);
    let picks = similar_picks(&s, me.id, &[(id, 1.0)], &reference, &[id], &[], None, limit(q.limit, 20, 50), &prefs, 0.001).await?;
    Ok(Json(SuggestionList { tracks: to_suggestions(&s.pool, with_reasons(picks, &reference, &prefs)).await? }))
}

// ---------------------------------------------------------------------------------------------
// Hangulat-mix és napi mixek

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoodMixRequest {
    pub mood: Mood,
    /// Tempótartomány (BPM); ha meg van adva, csak ismert tempójú szám jöhet.
    pub bpm_min: Option<f32>,
    pub bpm_max: Option<f32>,
    /// 1–100, alapból 40.
    pub limit: Option<u32>,
}

/// Hangulat és tempó szerinti mix, egymáshoz illő sorrendben (tempó, hangnem, energia).
#[utoipa::path(post, path = "/api/mixes", tag = "Ajánló", operation_id = "make_mix", request_body = MoodMixRequest,
    responses((status = 200, body = SuggestionList), (status = 400, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn mood_mix(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Json(req): Json<MoodMixRequest>) -> ApiResult<Json<SuggestionList>> {
    let (lo, hi) = (req.bpm_min.unwrap_or(0.0), req.bpm_max.unwrap_or(f32::MAX));
    if !lo.is_finite() || lo < 0.0 || hi < lo {
        return Err(ApiError::bad_request("invalid_tempo", "A tempótartomány hibás."));
    }
    let ranged = req.bpm_min.is_some() || req.bpm_max.is_some();
    let prefs = prefs(&s).await?;
    let taste = rec::taste(&s.pool, me.id).await?;
    let (cands, _) = rec::all_analyzed(&s.pool, me.id, taste.as_deref()).await?;
    let cands: Vec<Candidate> = cands.into_iter().filter(|c| !ranged || c.bpm.is_some_and(|b| b >= lo && b <= hi)).collect();
    let sims = rec::normalized_similarity(&cands);
    let mut scored: Vec<(Candidate, f32)> = cands
        .into_iter()
        .zip(sims)
        .filter_map(|(c, sim)| {
            let m = c.mood_score(req.mood)?;
            let fam = rec::score(&c, &Reference::default(), &prefs, sim);
            Some((c, m * 0.65 + fam * 0.35))
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.truncate(400);
    let picks = rec::smooth_order(rec::pick(scored, limit(req.limit, 40, 100), 0.08, prefs.artist_window, &[], None, &mut Rng::random()));
    let reason = format!("mood:{}", req.mood.key());
    let items = picks.into_iter().map(|p| (p.candidate, vec![reason.clone()])).collect();
    Ok(Json(SuggestionList { tracks: to_suggestions(&s.pool, items).await? }))
}

/// A számok albumainak borítói a számok sorrendjében, albumonként egyszer, legfeljebb 4.
async fn mix_covers(pool: &sqlx::PgPool, track_ids: &[i64]) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT cover FROM (
             SELECT DISTINCT ON (o.id) o.cover, u.ord
             FROM unnest($1::bigint[]) WITH ORDINALITY AS u(id, ord)
             JOIN tracks t ON t.id = u.id
             JOIN album_versions v ON v.id = t.version_id
             JOIN album_overview o ON o.id = v.album_id
             WHERE o.cover IS NOT NULL
             ORDER BY o.id, u.ord) x
         ORDER BY ord LIMIT 4",
    )
    .bind(track_ids)
    .fetch_all(pool)
    .await
}

async fn analyzed_count(pool: &sqlx::PgPool) -> sqlx::Result<(i64, i64)> {
    let r = sqlx::query!(
        r#"SELECT (SELECT count(*) FROM track_analysis WHERE embedding IS NOT NULL AND energy IS NOT NULL) AS "analyzed!",
                  (SELECT count(*) FROM tracks) AS "tracks!""#
    )
    .fetch_one(pool)
    .await?;
    Ok((r.analyzed, r.tracks))
}

async fn daily(s: &AppState, user_id: i64, analyzed: i64) -> ApiResult<Arc<Vec<rec::DailyMix>>> {
    let day = rec::mix_day(Local::now());
    if let Some(m) = s.mixes.get(user_id, day, analyzed) {
        return Ok(m);
    }
    let prefs = prefs(s).await?;
    let taste = rec::taste(&s.pool, user_id).await?;
    let (cands, names) = rec::all_analyzed(&s.pool, user_id, taste.as_deref()).await?;
    let mixes = Arc::new(rec::daily_mixes(&cands, &names, &prefs, user_id, day));
    s.mixes.put(user_id, day, analyzed, mixes.clone());
    Ok(mixes)
}

/// Egy napi mix a felfedezés oldalon.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MixSummary {
    pub mood: Mood,
    pub name: String,
    /// A leggyakoribb előadók (legfeljebb 3).
    pub artists: Vec<String>,
    pub track_count: u32,
    /// A mix első albumainak borítói (legfeljebb 4, a borítómozaikhoz).
    pub covers: Vec<String>,
}

/// „Mert sokat hallgattad: …”
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BecauseYouListened {
    /// Amit az utóbbi 30 napban a legtöbbet hallgatott.
    pub album: AlbumSummary,
    /// A hozzá leginkább hasonló albumok.
    pub albums: Vec<AlbumSummary>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Discover {
    /// Hány szám van gépileg elemezve (ezekből készülnek a javaslatok).
    pub analyzed: i64,
    pub tracks: i64,
    /// A napi mixek (hajnali 4-kor frissülnek); üres, amíg kevés szám van elemezve.
    pub mixes: Vec<MixSummary>,
    pub because: Option<BecauseYouListened>,
    /// Ritkán hallgatott kincsek: régóta (vagy soha) nem hallgatott, az ízléséhez illő albumok.
    pub rare: Vec<AlbumSummary>,
}

/// Albumok rangsora a jelöltekből: albumonként a három leghasonlóbb szám átlaga.
fn rank_albums(cands: &[Candidate], skip: &HashSet<i64>) -> Vec<i64> {
    let mut by_album: HashMap<i64, Vec<f32>> = HashMap::new();
    for c in cands.iter().filter(|c| !skip.contains(&c.album_id)) {
        by_album.entry(c.album_id).or_default().push(c.similarity);
    }
    let mut ranked: Vec<(i64, f32)> = by_album
        .into_iter()
        .map(|(id, mut sims)| {
            sims.sort_by(|a, b| b.total_cmp(a));
            let top = &sims[..sims.len().min(3)];
            (id, top.iter().sum::<f32>() / top.len() as f32)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    ranked.into_iter().map(|(id, _)| id).collect()
}

/// Legfeljebb `n` album, előadónként legfeljebb kettő.
fn varied(albums: Vec<AlbumSummary>, n: usize) -> Vec<AlbumSummary> {
    let mut per_artist: HashMap<i64, usize> = HashMap::new();
    albums
        .into_iter()
        .filter(|a| {
            let c = per_artist.entry(a.artist.id).or_default();
            *c += 1;
            *c <= 2
        })
        .take(n)
        .collect()
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DiscoverQuery {
    /// Soronként ennyi album (1–30, alapból 12).
    pub limit: Option<u32>,
}

/// A felfedezés oldal: napi mixek, „Mert sokat hallgattad…”, ritkán hallgatott kincsek.
#[utoipa::path(get, path = "/api/discover", tag = "Ajánló", operation_id = "discover", params(DiscoverQuery),
    responses((status = 200, body = Discover)), security(("token" = []), ("cookie" = [])))]
pub async fn discover(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Query(q): Query<DiscoverQuery>) -> ApiResult<Json<Discover>> {
    let n = limit(q.limit, 12, 30);
    let (analyzed, tracks) = analyzed_count(&s.pool).await?;
    let mut mixes = Vec::new();
    for m in daily(&s, me.id, analyzed).await?.iter() {
        mixes.push(MixSummary {
            mood: m.mood,
            name: m.mood.mix_name().to_owned(),
            artists: m.artists.clone(),
            track_count: m.track_ids.len() as u32,
            covers: mix_covers(&s.pool, &m.track_ids).await?,
        });
    }

    let top = sqlx::query_scalar!(
        r#"SELECT v.album_id AS "id!" FROM plays p JOIN tracks t ON t.id = p.track_id JOIN album_versions v ON v.id = t.version_id
           WHERE p.user_id = $1 AND p.played_at > now() - interval '30 days'
           GROUP BY v.album_id ORDER BY count(*) DESC, max(p.played_at) DESC LIMIT 1"#,
        me.id
    )
    .fetch_optional(&s.pool)
    .await?;
    let mut shown: HashSet<i64> = HashSet::new();
    let mut because = None;
    if let Some(album_id) = top {
        let direction = sqlx::query_scalar!(
            r#"SELECT avg(a.embedding)::text FROM track_analysis a JOIN tracks t ON t.id = a.track_id
               JOIN album_versions v ON v.id = t.version_id WHERE v.album_id = $1 AND a.embedding IS NOT NULL"#,
            album_id
        )
        .fetch_one(&s.pool)
        .await?;
        if let Some(direction) = direction {
            let cands = rec::near(&s.pool, me.id, &direction, 300, &[], false).await?;
            let ids = rank_albums(&cands, &HashSet::from([album_id]));
            let albums = varied(album_summaries(&s.pool, &ids[..ids.len().min(n * 2)]).await?, n);
            if let (Some(album), false) = (album_summaries(&s.pool, &[album_id]).await?.pop(), albums.is_empty()) {
                shown.insert(album_id);
                shown.extend(albums.iter().map(|a| a.id));
                because = Some(BecauseYouListened { album, albums });
            }
        }
    }

    let mut rare = Vec::new();
    if let Some(taste) = rec::taste(&s.pool, me.id).await? {
        let recent = sqlx::query_scalar!(
            r#"SELECT DISTINCT v.album_id AS "id!" FROM plays p JOIN tracks t ON t.id = p.track_id JOIN album_versions v ON v.id = t.version_id
               WHERE p.user_id = $1 AND p.played_at > now() - interval '90 days'"#,
            me.id
        )
        .fetch_all(&s.pool)
        .await?;
        shown.extend(recent);
        let cands = rec::near(&s.pool, me.id, &taste, 400, &[], false).await?;
        let ids = rank_albums(&cands, &shown);
        rare = varied(album_summaries(&s.pool, &ids[..ids.len().min(n * 2)]).await?, n);
    }
    Ok(Json(Discover { analyzed, tracks, mixes, because, rare }))
}

/// Egy napi mix számai.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MixDetail {
    pub mood: Mood,
    pub name: String,
    pub tracks: Vec<Suggestion>,
}

/// Egy napi mix (`calm`, `energy`, `focus`, `evening`) számai, a lejátszás sorrendjében.
#[utoipa::path(get, path = "/api/mixes/{mood}", tag = "Ajánló", operation_id = "daily_mix", params(("mood" = Mood, Path)),
    responses((status = 200, body = MixDetail), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn daily_mix(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(mood): Path<String>) -> ApiResult<Json<MixDetail>> {
    let mood = Mood::parse(&mood).ok_or_else(|| ApiError::not_found("mix"))?;
    let (analyzed, _) = analyzed_count(&s.pool).await?;
    let mixes = daily(&s, me.id, analyzed).await?;
    let mix = mixes.iter().find(|m| m.mood == mood).ok_or_else(|| ApiError::not_found("mix"))?;
    let infos = rec::candidates_of(&s.pool, me.id, &mix.track_ids).await?;
    let reason = format!("mood:{}", mood.key());
    let items = infos.into_iter().map(|c| (c, vec![reason.clone()])).collect();
    Ok(Json(MixDetail { mood, name: mood.mix_name().to_owned(), tracks: to_suggestions(&s.pool, items).await? }))
}

// ---------------------------------------------------------------------------------------------
// Visszajelzés

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    /// Az elején átugrotta (enyhe negatív jel).
    Skip,
    /// „Ne javasold”.
    Hide,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackRequest {
    pub track_id: i64,
    pub kind: FeedbackKind,
}

/// Visszajelzés egy javasolt számra: átugrás az első 30 másodpercben, vagy „Ne javasold”.
#[utoipa::path(post, path = "/api/recommendations/feedback", tag = "Ajánló", operation_id = "recommend_feedback", request_body = FeedbackRequest,
    responses((status = 204), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn feedback(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Json(req): Json<FeedbackRequest>) -> ApiResult<StatusCode> {
    let kind = match req.kind {
        FeedbackKind::Skip => "skip",
        FeedbackKind::Hide => "hide",
    };
    let exists = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM tracks WHERE id = $1) AS "e!""#, req.track_id).fetch_one(&s.pool).await?;
    if !exists {
        return Err(ApiError::not_found("szám"));
    }
    sqlx::query!(
        "INSERT INTO recommend_feedback (user_id, track_id, kind) VALUES ($1, $2, $3)
         ON CONFLICT (user_id, track_id) WHERE kind = 'hide' DO NOTHING",
        me.id,
        req.track_id,
        kind
    )
    .execute(&s.pool)
    .await?;
    if matches!(req.kind, FeedbackKind::Hide) {
        s.mixes.forget(me.id);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A „Ne javasold” visszavonása.
#[utoipa::path(delete, path = "/api/recommendations/feedback/{id}", tag = "Ajánló", operation_id = "undo_recommend_feedback", params(("id" = i64, Path, description = "A szám azonosítója")),
    responses((status = 204)), security(("token" = []), ("cookie" = [])))]
pub async fn undo_feedback(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    sqlx::query!("DELETE FROM recommend_feedback WHERE user_id = $1 AND track_id = $2 AND kind = 'hide'", me.id, id).execute(&s.pool).await?;
    s.mixes.forget(me.id);
    Ok(StatusCode::NO_CONTENT)
}
