//! Ajánló: végtelen rádió, automatikus folytatás, hasonló számok, napi mixek, hangulat-mix,
//! „Mert sokat hallgattad…” és ritkán hallgatott kincsek.
//!
//! Minden a szerveren készül, a zeneelemzés eredményeiből (hasonlósági ujjlenyomat, tempó,
//! hangnem, energia és hangulat) és a felhasználó előzményeiből. A jelöltek a hasonlósági
//! ujjlenyomat szerinti legközelebbi számok (pgvector, HNSW); a pontozás a hasonlóságot, a
//! tempó- és hangnem-illeszkedést, a hangulat közelségét és a „felfedezés mértékét” (ismerős
//! kedvencek ↔ ritkán hallott számok) súlyozza; a válogatás közben ugyanaz az előadó csak
//! ritkábban jöhet (admin-beállítás), és egy album két száma nem jön egymás után.

use std::collections::{HashMap, HashSet};
use std::f32::consts::SQRT_2;
use std::sync::{Arc, Mutex};

use chrono::{Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;

use crate::settings::Settings;

/// A négy hangulat: a napi mixek és a mixkészítő.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    /// Nyugalom / nyugodt.
    Calm,
    /// Energia / pörgős.
    Energy,
    /// Fókusz.
    Focus,
    /// Esti.
    Evening,
}

impl Mood {
    pub const ALL: [Mood; 4] = [Mood::Calm, Mood::Energy, Mood::Focus, Mood::Evening];

    pub fn key(self) -> &'static str {
        match self {
            Mood::Calm => "calm",
            Mood::Energy => "energy",
            Mood::Focus => "focus",
            Mood::Evening => "evening",
        }
    }

    /// A napi mix neve.
    pub fn mix_name(self) -> &'static str {
        match self {
            Mood::Calm => "Nyugalom",
            Mood::Energy => "Energia",
            Mood::Focus => "Fókusz",
            Mood::Evening => "Esti",
        }
    }

    pub fn parse(s: &str) -> Option<Mood> {
        Mood::ALL.into_iter().find(|m| m.key() == s)
    }
}

/// Egy szám adatai az ajánláshoz.
#[derive(Debug, Clone, Default)]
pub struct Candidate {
    pub track_id: i64,
    pub album_id: i64,
    /// Az előadó kisbetűs neve (a szám előadója, ha nincs, az albumé): a változatossághoz.
    pub artist: String,
    /// A cím kisbetűvel: ugyanaz a szám más verzióban ne jöjjön újra.
    pub title: String,
    pub bpm: Option<f32>,
    pub camelot: Option<String>,
    pub energy: Option<f32>,
    pub valence: Option<f32>,
    pub danceability: Option<f32>,
    pub happy: Option<f32>,
    pub sad: Option<f32>,
    pub relaxed: Option<f32>,
    pub aggressive: Option<f32>,
    pub party: Option<f32>,
    /// 0–1: mennyire hasonlít a kiinduláshoz (vagy az ízléshez).
    pub similarity: f32,
    /// Hányszor hallgatta a felhasználó.
    pub plays: i64,
    pub favorite: bool,
    /// Hányszor ugrotta át az elején az utóbbi 60 napban.
    pub skips: i64,
}

impl Candidate {
    /// Mennyire illik a hangulathoz (0–1); `None`, ha a szám még nincs gépileg elemezve.
    pub fn mood_score(&self, mood: Mood) -> Option<f32> {
        let e = self.energy?;
        let v = self.valence.unwrap_or(0.5);
        let relaxed = self.relaxed.unwrap_or(0.5);
        let aggressive = self.aggressive.unwrap_or(0.2);
        let party = self.party.unwrap_or(0.3);
        let dance = self.danceability.unwrap_or(0.5);
        let sad = self.sad.unwrap_or(0.3);
        let score = match mood {
            Mood::Calm => (relaxed * 0.5 + (1.0 - e) * 0.5) * (1.0 - aggressive * 0.5),
            Mood::Energy => e * 0.5 + party * 0.25 + dance * 0.25,
            Mood::Focus => (1.0 - (e - 0.45).abs() * 2.2).max(0.0) * (1.0 - aggressive) * (1.0 - party * 0.6) * (1.0 - (v - 0.5).abs()),
            Mood::Evening => (1.0 - (e - 0.3).abs() * 2.0).max(0.0) * 0.6 + sad * 0.2 + relaxed * 0.2,
        };
        Some(score.clamp(0.0, 1.0))
    }

    /// A számhoz leginkább illő hangulat.
    pub fn dominant_mood(&self) -> Option<Mood> {
        Mood::ALL
            .into_iter()
            .filter_map(|m| self.mood_score(m).map(|s| (m, s)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(m, _)| m)
    }
}

/// Amihez a jelölteket mérjük: az utolsó (vagy a kiinduló) szám tempója, hangneme, hangulata.
#[derive(Debug, Clone, Default)]
pub struct Reference {
    pub bpm: Option<f32>,
    pub camelot: Option<String>,
    pub energy: Option<f32>,
    pub valence: Option<f32>,
    pub mood: Option<Mood>,
}

impl Reference {
    pub fn of(c: &Candidate) -> Self {
        Self { bpm: c.bpm, camelot: c.camelot.clone(), energy: c.energy, valence: c.valence, mood: c.dominant_mood() }
    }
}

/// Az admin csúszkái 0–1 között.
#[derive(Debug, Clone, Copy)]
pub struct Prefs {
    /// 0: ismerős kedvencek … 1: ritkán hallott számok.
    pub discovery: f32,
    /// 0: laza (több véletlen) … 1: szigorú (a leghasonlóbbak).
    pub strictness: f32,
    /// Ennyi számon belül ugyanaz az előadó nem jön újra (1–6).
    pub artist_window: usize,
}

impl Prefs {
    pub fn from_settings(s: &Settings) -> Self {
        let unit = |v: u8| f32::from(v.min(100)) / 100.0;
        Self {
            discovery: unit(s.recommend_discovery),
            strictness: unit(s.recommend_strictness),
            artist_window: 1 + (unit(s.recommend_artist_spacing) * 5.0).round() as usize,
        }
    }

    /// A véletlen szerepe a válogatásban.
    pub fn temperature(&self) -> f32 {
        0.03 + (1.0 - self.strictness) * 0.2
    }
}

/// Tempó-közelség 0–1 között (a fele és a dupla tempó is illik).
pub fn tempo_closeness(a: f32, b: f32) -> f32 {
    if a <= 0.0 || b <= 0.0 {
        return 0.0;
    }
    let ratio = |x: f32, y: f32| x.min(y) / x.max(y);
    let best = ratio(a, b).max(ratio(a * 2.0, b)).max(ratio(a, b * 2.0));
    ((best - 0.85) / 0.15).clamp(0.0, 1.0)
}

fn parse_camelot(s: &str) -> Option<(u8, char)> {
    let s = s.trim();
    let letter = s.chars().last()?.to_ascii_uppercase();
    let n: u8 = s[..s.len() - 1].parse().ok()?;
    ((1..=12).contains(&n) && (letter == 'A' || letter == 'B')).then_some((n, letter))
}

/// Hangnem-illeszkedés a Camelot-kerék szerint: azonos 1, szomszédos vagy párhuzamos 0,8,
/// különben 0.
pub fn camelot_compat(a: &str, b: &str) -> f32 {
    let (Some((na, la)), Some((nb, lb))) = (parse_camelot(a), parse_camelot(b)) else {
        return 0.0;
    };
    if na == nb && la == lb {
        return 1.0;
    }
    let step = (i16::from(na) - i16::from(nb)).rem_euclid(12);
    if (la == lb && (step == 1 || step == 11)) || (na == nb && la != lb) { 0.8 } else { 0.0 }
}

fn familiarity(plays: i64) -> f32 {
    ((1.0 + plays.max(0) as f32).ln() / 11f32.ln()).min(1.0)
}

/// Mennyire illik a felhasználó felfedezési kedvéhez (0–1).
fn preference(c: &Candidate, prefs: &Prefs) -> f32 {
    let fam = familiarity(c.plays);
    let mut p = (1.0 - prefs.discovery) * fam + prefs.discovery * (1.0 - fam);
    if c.favorite {
        p += 0.15 * (1.0 - prefs.discovery);
    }
    (p - 0.1 * c.skips.min(3) as f32).clamp(0.0, 1.0)
}

/// A jelölt pontszáma (0–1). A `sim` a jelöltek között 0–1-re vetített hasonlóság.
pub fn score(c: &Candidate, r: &Reference, prefs: &Prefs, sim: f32) -> f32 {
    let mut total = 0.45 * sim;
    let mut weight = 0.45;
    if let (Some(a), Some(b)) = (r.bpm, c.bpm) {
        total += 0.15 * tempo_closeness(a, b);
        weight += 0.15;
    }
    if let (Some(a), Some(b)) = (&r.camelot, &c.camelot) {
        total += 0.10 * camelot_compat(a, b);
        weight += 0.10;
    }
    if let (Some(e0), Some(e)) = (r.energy, c.energy) {
        let d = ((e - e0).powi(2) + (c.valence.unwrap_or(0.5) - r.valence.unwrap_or(0.5)).powi(2)).sqrt() / SQRT_2;
        total += 0.15 * (1.0 - d.min(1.0));
        weight += 0.15;
    }
    total += 0.15 * preference(c, prefs);
    weight += 0.15;
    total / weight
}

/// Miért javasoljuk: rövid kódok, az appok fordítják le (`tempo`, `key`, `mood:calm`,
/// `favorite`, `often`, `rare`, `similar`).
pub fn reasons(c: &Candidate, r: &Reference, prefs: &Prefs) -> Vec<String> {
    let mut out = Vec::new();
    if let (Some(a), Some(b)) = (r.bpm, c.bpm)
        && tempo_closeness(a, b) >= 0.8
    {
        out.push("tempo".to_owned());
    }
    if let (Some(a), Some(b)) = (&r.camelot, &c.camelot)
        && camelot_compat(a, b) >= 0.8
    {
        out.push("key".to_owned());
    }
    if let Some(m) = r.mood
        && c.dominant_mood() == Some(m)
    {
        out.push(format!("mood:{}", m.key()));
    }
    if c.favorite {
        out.push("favorite".to_owned());
    } else if c.plays >= 5 {
        out.push("often".to_owned());
    } else if c.plays == 0 && prefs.discovery >= 0.5 {
        out.push("rare".to_owned());
    }
    if out.is_empty() {
        out.push("similar".to_owned());
    }
    out.truncate(3);
    out
}

/// Kis, magolható véletlenszám-generátor (SplitMix64): a napi mix egy napig ugyanaz.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn random() -> Self {
        let mut b = [0u8; 8];
        rand::fill(&mut b);
        Self(u64::from_le_bytes(b))
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Egyenletes eloszlás a (0, 1) nyílt intervallumon.
    pub fn unit(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32 + 0.5) / (1u64 << 24) as f32
    }

    fn gumbel(&mut self) -> f32 {
        -(-self.unit().ln()).ln()
    }
}

/// Egy kiválasztott szám.
#[derive(Debug, Clone)]
pub struct Pick {
    pub candidate: Candidate,
    pub score: f32,
}

/// `n` szám a pontozott jelöltekből: súlyozott véletlen (Gumbel-trükk, a `temperature`
/// szerint), közben ugyanaz az előadó csak `artist_window` szám után jöhet újra, és egy album
/// két száma nem jön egymás után. Ha nincs ilyen jelölt, annak az előadónak a száma jön, amelyik
/// a legrégebben szólt. A `recent` a már elhangzott (vagy a sorban lévő) számok előadói,
/// időrendben; az `after_album` annak az albuma, ami közvetlenül előtte szól.
pub fn pick(scored: Vec<(Candidate, f32)>, n: usize, temperature: f32, artist_window: usize, recent: &[String], after_album: Option<i64>, rng: &mut Rng) -> Vec<Pick> {
    let mut keyed: Vec<(f32, Candidate, f32)> = scored.into_iter().map(|(c, s)| (s / temperature.max(1e-3) + rng.gumbel(), c, s)).collect();
    keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut seen_titles: HashSet<(i64, String)> = HashSet::new();
    let mut remaining: Vec<(Candidate, f32)> = keyed.into_iter().filter(|(_, c, _)| seen_titles.insert((c.album_id, c.title.clone()))).map(|(_, c, s)| (c, s)).collect();
    let mut artists: Vec<String> = recent.to_vec();
    let mut out: Vec<Pick> = Vec::with_capacity(n);
    while out.len() < n && !remaining.is_empty() {
        let last_album = out.last().map(|p| p.candidate.album_id).or(after_album);
        let blocked: Vec<&String> = artists.iter().rev().take(artist_window.saturating_sub(1)).collect();
        let album_ok = |c: &Candidate| Some(c.album_id) != last_album;
        let idx = remaining
            .iter()
            .position(|(c, _)| album_ok(c) && !blocked.contains(&&c.artist))
            .or_else(|| {
                // Mindegyik előadó szólt nemrég: a legrégebben szólté jön.
                let last_seen = |c: &Candidate| artists.iter().rposition(|a| *a == c.artist);
                remaining.iter().enumerate().filter(|(_, (c, _))| album_ok(c)).min_by_key(|(i, (c, _))| (last_seen(c), *i)).map(|(i, _)| i)
            })
            .unwrap_or(0);
        let (c, s) = remaining.remove(idx);
        artists.push(c.artist.clone());
        out.push(Pick { candidate: c, score: s });
    }
    out
}

/// Sorrend, ahogy egy DJ fűzné: az első marad, utána mindig a tempóban, hangnemben és
/// energiában legközelebbi következik (ne ugorjon 70-ről 140 BPM-re).
pub fn smooth_order(mut picks: Vec<Pick>) -> Vec<Pick> {
    if picks.len() < 3 {
        return picks;
    }
    let mut out = vec![picks.remove(0)];
    while !picks.is_empty() {
        let last = &out[out.len() - 1].candidate;
        let cost = |c: &Candidate| {
            let tempo = match (last.bpm, c.bpm) {
                (Some(a), Some(b)) => 1.0 - tempo_closeness(a, b),
                _ => 0.5,
            };
            let key = match (&last.camelot, &c.camelot) {
                (Some(a), Some(b)) => 1.0 - camelot_compat(a, b),
                _ => 0.5,
            };
            let energy = match (last.energy, c.energy) {
                (Some(a), Some(b)) => (a - b).abs(),
                _ => 0.25,
            };
            let album = if last.album_id == c.album_id { 1.0 } else { 0.0 };
            tempo + key * 0.5 + energy + album
        };
        let i = picks.iter().enumerate().min_by(|a, b| cost(&a.1.candidate).total_cmp(&cost(&b.1.candidate))).map(|(i, _)| i).unwrap_or(0);
        out.push(picks.remove(i));
    }
    out
}

/// A jelöltek hasonlóságát 0–1 közé vetíti (a legkevésbé hasonló 0, a leghasonlóbb 1).
pub fn normalized_similarity(cands: &[Candidate]) -> Vec<f32> {
    let (lo, hi) = cands.iter().fold((f32::MAX, f32::MIN), |(lo, hi), c| (lo.min(c.similarity), hi.max(c.similarity)));
    cands.iter().map(|c| if hi > lo { (c.similarity - lo) / (hi - lo) } else { 1.0 }).collect()
}

/// A pgvector szöveges alakja → számok.
pub fn parse_vector(s: &str) -> Vec<f32> {
    s.trim().trim_start_matches('[').trim_end_matches(']').split(',').filter_map(|x| x.trim().parse().ok()).collect()
}

/// Számok → a pgvector szöveges alakja.
pub fn vector_text(v: &[f32]) -> String {
    let mut s = String::with_capacity(v.len() * 10 + 2);
    s.push('[');
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!("{x:.6}"));
    }
    s.push(']');
    s
}

/// Súlyozott középpont (a hasonlósági ujjlenyomatok normáltak, így az irány számít).
pub fn centroid(vectors: &[(Vec<f32>, f32)]) -> Option<Vec<f32>> {
    let dim = vectors.iter().map(|(v, _)| v.len()).max()?;
    let mut sum = vec![0f32; dim];
    let mut total = 0f32;
    for (v, w) in vectors {
        if v.len() != dim || *w <= 0.0 {
            continue;
        }
        for (s, x) in sum.iter_mut().zip(v) {
            *s += x * w;
        }
        total += w;
    }
    if total <= 0.0 {
        return None;
    }
    let norm = sum.iter().map(|x| x * x).sum::<f32>().sqrt();
    (norm > 0.0).then(|| sum.into_iter().map(|x| x / norm).collect())
}

/// A „napi” mix napja: hajnali 4-kor vált.
pub fn mix_day(now: chrono::DateTime<Local>) -> NaiveDate {
    (now - Duration::hours(4)).date_naive()
}

fn day_seed(user_id: i64, day: NaiveDate, salt: u64) -> u64 {
    let days = day.signed_duration_since(NaiveDate::from_ymd_opt(2000, 1, 1).expect("érvényes dátum")).num_days();
    (user_id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (days as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ salt
}

/// Egy napi mix.
#[derive(Debug, Clone)]
pub struct DailyMix {
    pub mood: Mood,
    pub track_ids: Vec<i64>,
    /// A leggyakoribb előadók (megjelenítéshez, eredeti írásmóddal).
    pub artists: Vec<String>,
}

/// Mixenként ennyi szám.
pub const MIX_SIZE: usize = 40;
/// Ennél kevesebb illő számból nem készül mix.
pub const MIX_MIN: usize = 8;

/// Hangulatonként a számok helyezése a zenetárban (0: legkevésbé, 1: leginkább illő).
fn mood_percentiles(cands: &[Candidate]) -> Vec<[f32; 4]> {
    let mut out = vec![[0f32; 4]; cands.len()];
    for (m, mood) in Mood::ALL.into_iter().enumerate() {
        let mut order: Vec<(usize, f32)> = cands.iter().enumerate().map(|(i, c)| (i, c.mood_score(mood).unwrap_or(0.0))).collect();
        order.sort_by(|a, b| a.1.total_cmp(&b.1));
        let last = order.len().saturating_sub(1).max(1) as f32;
        for (rank, (i, _)) in order.into_iter().enumerate() {
            out[i][m] = rank as f32 / last;
        }
    }
    out
}

/// Minden szám egy hangulathoz: ahhoz, amelyikhez a zenetárhoz képest a leginkább illik, de
/// egy hangulat legfeljebb a számok negyedét kapja (kis zenetárban is mind a négy mix megtelik).
fn assign_moods(ranks: &[[f32; 4]]) -> Vec<usize> {
    let quota = ranks.len().div_ceil(4);
    let mut pairs: Vec<(usize, usize, f32)> = ranks.iter().enumerate().flat_map(|(i, r)| (0..4).map(move |m| (i, m, r[m]))).collect();
    pairs.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));
    let mut home = vec![usize::MAX; ranks.len()];
    let mut filled = [0usize; 4];
    for (i, m, _) in pairs {
        if home[i] == usize::MAX && filled[m] < quota {
            home[i] = m;
            filled[m] += 1;
        }
    }
    home
}

/// A négy napi mix a felhasználó ízlése szerint. Minden szám abba a mixbe kerül, amelynek a
/// hangulatához a zenetárhoz képest a leginkább illik (így a mixek nagyjából egyformán
/// telnek, és egy szám csak egy mixben van). A hasonlóság az ízléshez mért, ha van előzmény.
pub fn daily_mixes(cands: &[Candidate], names: &HashMap<i64, String>, prefs: &Prefs, user_id: i64, day: NaiveDate) -> Vec<DailyMix> {
    let sims = normalized_similarity(cands);
    let ranks = mood_percentiles(cands);
    let home = assign_moods(&ranks);
    let mut out = Vec::new();
    for (m, mood) in Mood::ALL.into_iter().enumerate() {
        let mut rng = Rng::new(day_seed(user_id, day, m as u64 + 1));
        let scored: Vec<(Candidate, f32)> = cands
            .iter()
            .enumerate()
            .filter(|(i, c)| home[*i] == m && c.energy.is_some())
            .map(|(i, c)| (c.clone(), ranks[i][m] * 0.6 + sims[i] * 0.25 + preference(c, prefs) * 0.15))
            .collect();
        let picks = smooth_order(pick(scored, MIX_SIZE, 0.08, prefs.artist_window, &[], None, &mut rng));
        if picks.len() < MIX_MIN {
            continue;
        }
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for p in &picks {
            if let Some(name) = names.get(&p.candidate.track_id) {
                *counts.entry(name.as_str()).or_default() += 1;
            }
        }
        let mut top: Vec<(&str, usize)> = counts.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        out.push(DailyMix {
            mood,
            track_ids: picks.iter().map(|p| p.candidate.track_id).collect(),
            artists: top.into_iter().take(3).map(|(a, _)| a.to_owned()).collect(),
        });
    }
    out
}

/// A napi mixek felhasználónként, egy napig (a mix ne változzon egy lejátszás miatt nap közben).
/// Ha azóta jóval több szám lett elemezve (az első elemzés még fut), újra készül.
#[derive(Default)]
pub struct MixCache {
    inner: Mutex<HashMap<i64, CachedMixes>>,
}

struct CachedMixes {
    day: NaiveDate,
    analyzed: i64,
    mixes: Arc<Vec<DailyMix>>,
}

impl MixCache {
    pub fn get(&self, user_id: i64, day: NaiveDate, analyzed: i64) -> Option<Arc<Vec<DailyMix>>> {
        let map = self.inner.lock().ok()?;
        let c = map.get(&user_id)?;
        let fresh = c.day == day && c.mixes.len() == Mood::ALL.len() && analyzed * 9 <= c.analyzed * 10;
        fresh.then(|| c.mixes.clone())
    }

    pub fn put(&self, user_id: i64, day: NaiveDate, analyzed: i64, mixes: Arc<Vec<DailyMix>>) {
        if let Ok(mut map) = self.inner.lock() {
            map.retain(|_, c| c.day == day);
            map.insert(user_id, CachedMixes { day, analyzed, mixes });
        }
    }

    /// A felhasználó mixei újra készülnek (pl. „Ne javasold” után).
    pub fn forget(&self, user_id: i64) {
        if let Ok(mut map) = self.inner.lock() {
            map.remove(&user_id);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Adatbázis

/// A hasonlósági ujjlenyomatok (azonosító → vektor) a megadott számokhoz.
pub async fn embeddings(pool: &PgPool, ids: &[i64]) -> sqlx::Result<HashMap<i64, Vec<f32>>> {
    let rows = sqlx::query!(r#"SELECT track_id, embedding::text AS "e!" FROM track_analysis WHERE track_id = ANY($1) AND embedding IS NOT NULL"#, ids)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(|r| (r.track_id, parse_vector(&r.e))).collect())
}

/// A felhasználó ízlése: az utóbbi 90 nap lejátszásainak és a kedvenceinek középpontja.
pub async fn taste(pool: &PgPool, user_id: i64) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar!(
        r#"SELECT avg(a.embedding)::text FROM track_analysis a
           WHERE a.embedding IS NOT NULL AND a.track_id IN (
               SELECT track_id FROM plays WHERE user_id = $1 AND played_at > now() - interval '90 days'
               UNION SELECT track_id FROM favorite_tracks WHERE user_id = $1)"#,
        user_id
    )
    .fetch_one(pool)
    .await
}

/// A legközelebbi `limit` szám a megadott irányhoz (pgvector HNSW), a felhasználó adataival.
/// Kimarad: az `exclude`, a „Ne javasold” jelölésűek, és ha `skip_recent`, az utóbbi 6 órában
/// hallgatottak. Albumonként csak a legjobb verzió számai jönnek.
pub async fn near(pool: &PgPool, user_id: i64, direction: &str, limit: i64, exclude: &[i64], skip_recent: bool) -> sqlx::Result<Vec<Candidate>> {
    let mut tx = pool.begin().await?;
    // Az index alapból csak 40 jelöltet adna; a szűrés után is maradjon elég.
    sqlx::query("SET LOCAL hnsw.ef_search = 400").execute(&mut *tx).await?;
    sqlx::query("SET LOCAL hnsw.iterative_scan = relaxed_order").execute(&mut *tx).await?;
    let rows = sqlx::query!(
        // MATERIALIZED: különben a tervező albumonként újra lefuttatja a közelségi keresést
        // (élő zenetáron 5 mp helyett 35 ms).
        r#"WITH n AS MATERIALIZED (
               SELECT track_id, (1 - (embedding <=> $2::text::vector))::real AS sim
               FROM track_analysis WHERE embedding IS NOT NULL
               ORDER BY embedding <=> $2::text::vector LIMIT $3
           )
           SELECT t.id, v.album_id, lower(COALESCE(t.artist, o.artist_name)) AS "artist!", lower(t.title) AS "title!",
                  a.bpm, a.camelot, a.energy, a.valence, a.danceability,
                  (a.moods->>'happy')::real AS happy, (a.moods->>'sad')::real AS sad, (a.moods->>'relaxed')::real AS relaxed,
                  (a.moods->>'aggressive')::real AS aggressive, (a.moods->>'party')::real AS party,
                  n.sim AS "sim!", COALESCE(pc.n, 0) AS "plays!", (f.track_id IS NOT NULL) AS "favorite!", COALESCE(fb.skips, 0) AS "skips!"
           FROM n
           JOIN track_analysis a ON a.track_id = n.track_id
           JOIN tracks t ON t.id = n.track_id
           JOIN album_versions v ON v.id = t.version_id
           JOIN album_overview o ON o.id = v.album_id AND o.best_version_id = v.id
           LEFT JOIN (SELECT track_id, count(*) AS n, max(played_at) AS last FROM plays WHERE user_id = $1 GROUP BY track_id) pc ON pc.track_id = t.id
           LEFT JOIN favorite_tracks f ON f.user_id = $1 AND f.track_id = t.id
           LEFT JOIN (SELECT track_id, count(*) FILTER (WHERE kind = 'skip' AND at > now() - interval '60 days') AS skips,
                             bool_or(kind = 'hide') AS hidden
                      FROM recommend_feedback WHERE user_id = $1 GROUP BY track_id) fb ON fb.track_id = t.id
           WHERE t.id <> ALL($4) AND NOT COALESCE(fb.hidden, false)
             AND NOT ($5 AND pc.last IS NOT NULL AND pc.last > now() - interval '6 hours')"#,
        user_id,
        direction,
        limit,
        exclude,
        skip_recent
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(rows
        .into_iter()
        .map(|r| Candidate {
            track_id: r.id,
            album_id: r.album_id,
            artist: r.artist,
            title: r.title,
            bpm: r.bpm,
            camelot: r.camelot,
            energy: r.energy,
            valence: r.valence,
            danceability: r.danceability,
            happy: r.happy,
            sad: r.sad,
            relaxed: r.relaxed,
            aggressive: r.aggressive,
            party: r.party,
            similarity: r.sim,
            plays: r.plays,
            favorite: r.favorite,
            skips: r.skips,
        })
        .collect())
}

/// Minden gépileg elemzett szám (a napi mixekhez és a hangulat-mixhez). A hasonlóság az
/// ízléshez mért, ha van; különben 0,5. A „Ne javasold” jelölésűek kimaradnak.
pub async fn all_analyzed(pool: &PgPool, user_id: i64, taste: Option<&str>) -> sqlx::Result<(Vec<Candidate>, HashMap<i64, String>)> {
    let rows = sqlx::query!(
        r#"SELECT t.id, v.album_id, COALESCE(t.artist, o.artist_name) AS "artist!", lower(t.title) AS "title!",
                  a.bpm, a.camelot, a.energy, a.valence, a.danceability,
                  (a.moods->>'happy')::real AS happy, (a.moods->>'sad')::real AS sad, (a.moods->>'relaxed')::real AS relaxed,
                  (a.moods->>'aggressive')::real AS aggressive, (a.moods->>'party')::real AS party,
                  (CASE WHEN $2::text IS NULL THEN 0.5 ELSE 1 - (a.embedding <=> $2::text::vector) END)::real AS "sim!",
                  COALESCE(pc.n, 0) AS "plays!", (f.track_id IS NOT NULL) AS "favorite!", COALESCE(fb.skips, 0) AS "skips!"
           FROM track_analysis a
           JOIN tracks t ON t.id = a.track_id
           JOIN album_versions v ON v.id = t.version_id
           JOIN album_overview o ON o.id = v.album_id AND o.best_version_id = v.id
           LEFT JOIN (SELECT track_id, count(*) AS n FROM plays WHERE user_id = $1 GROUP BY track_id) pc ON pc.track_id = t.id
           LEFT JOIN favorite_tracks f ON f.user_id = $1 AND f.track_id = t.id
           LEFT JOIN (SELECT track_id, count(*) FILTER (WHERE kind = 'skip' AND at > now() - interval '60 days') AS skips,
                             bool_or(kind = 'hide') AS hidden
                      FROM recommend_feedback WHERE user_id = $1 GROUP BY track_id) fb ON fb.track_id = t.id
           WHERE a.embedding IS NOT NULL AND a.energy IS NOT NULL AND NOT COALESCE(fb.hidden, false)"#,
        user_id,
        taste
    )
    .fetch_all(pool)
    .await?;
    let mut names = HashMap::with_capacity(rows.len());
    let cands = rows
        .into_iter()
        .map(|r| {
            let artist = r.artist.to_lowercase();
            names.insert(r.id, r.artist);
            Candidate {
                track_id: r.id,
                album_id: r.album_id,
                artist,
                title: r.title,
                bpm: r.bpm,
                camelot: r.camelot,
                energy: r.energy,
                valence: r.valence,
                danceability: r.danceability,
                happy: r.happy,
                sad: r.sad,
                relaxed: r.relaxed,
                aggressive: r.aggressive,
                party: r.party,
                similarity: r.sim,
                plays: r.plays,
                favorite: r.favorite,
                skips: r.skips,
            }
        })
        .collect();
    Ok((cands, names))
}

/// A megadott számok adatai (a kiinduláshoz: tempó, hangnem, hangulat, előadó).
pub async fn candidates_of(pool: &PgPool, user_id: i64, ids: &[i64]) -> sqlx::Result<Vec<Candidate>> {
    let rows = sqlx::query!(
        r#"SELECT t.id, v.album_id, lower(COALESCE(t.artist, o.artist_name)) AS "artist!", lower(t.title) AS "title!",
                  a.bpm, a.camelot, a.energy, a.valence, a.danceability,
                  (a.moods->>'happy')::real AS happy, (a.moods->>'sad')::real AS sad, (a.moods->>'relaxed')::real AS relaxed,
                  (a.moods->>'aggressive')::real AS aggressive, (a.moods->>'party')::real AS party,
                  (SELECT count(*) FROM plays p WHERE p.user_id = $1 AND p.track_id = t.id) AS "plays!"
           FROM tracks t
           JOIN album_versions v ON v.id = t.version_id
           JOIN album_overview o ON o.id = v.album_id
           LEFT JOIN track_analysis a ON a.track_id = t.id
           WHERE t.id = ANY($2)"#,
        user_id,
        ids
    )
    .fetch_all(pool)
    .await?;
    let by_id: HashMap<i64, Candidate> = rows
        .into_iter()
        .map(|r| {
            (
                r.id,
                Candidate {
                    track_id: r.id,
                    album_id: r.album_id,
                    artist: r.artist,
                    title: r.title,
                    bpm: r.bpm,
                    camelot: r.camelot,
                    energy: r.energy,
                    valence: r.valence,
                    danceability: r.danceability,
                    happy: r.happy,
                    sad: r.sad,
                    relaxed: r.relaxed,
                    aggressive: r.aggressive,
                    party: r.party,
                    plays: r.plays,
                    ..Default::default()
                },
            )
        })
        .collect();
    Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(id: i64, album: i64, artist: &str, bpm: f32, key: &str) -> Candidate {
        Candidate { track_id: id, album_id: album, artist: artist.into(), title: format!("{id}"), bpm: Some(bpm), camelot: Some(key.into()), ..Default::default() }
    }

    #[test]
    fn camelot_wheel() {
        assert_eq!(camelot_compat("8A", "8A"), 1.0);
        assert_eq!(camelot_compat("8A", "9A"), 0.8);
        assert_eq!(camelot_compat("12B", "1B"), 0.8);
        assert_eq!(camelot_compat("8A", "8B"), 0.8);
        assert_eq!(camelot_compat("8A", "10A"), 0.0);
        assert_eq!(camelot_compat("8A", "9B"), 0.0);
        assert_eq!(camelot_compat("x", "8A"), 0.0);
    }

    #[test]
    fn tempo() {
        assert!((tempo_closeness(120.0, 120.0) - 1.0).abs() < 1e-5);
        assert!(tempo_closeness(120.0, 123.0) > 0.8);
        assert!((tempo_closeness(70.0, 140.0) - 1.0).abs() < 1e-5, "a dupla tempó is illik");
        assert_eq!(tempo_closeness(90.0, 128.0), 0.0);
    }

    #[test]
    fn pick_keeps_artists_apart() {
        let scored: Vec<(Candidate, f32)> = (0..12).map(|i| (cand(i, i, if i < 8 { "a" } else { "b" }, 120.0, "8A"), 1.0 - i as f32 * 0.01)).collect();
        let picks = pick(scored, 6, 0.001, 3, &[], None, &mut Rng::new(1));
        let artists: Vec<&str> = picks.iter().map(|p| p.candidate.artist.as_str()).collect();
        // Csak két előadó van: felváltva jönnek (mindig a legrégebben szólt).
        assert_eq!(artists, ["a", "b", "a", "b", "a", "b"]);
        assert_eq!(picks.len(), 6);
        let ids: HashSet<i64> = picks.iter().map(|p| p.candidate.track_id).collect();
        assert_eq!(ids.len(), 6);
    }

    #[test]
    fn pick_never_repeats_album_back_to_back() {
        let scored: Vec<(Candidate, f32)> = (0..6).map(|i| (cand(i, i / 3, &format!("x{i}"), 120.0, "8A"), 1.0)).collect();
        let picks = pick(scored, 4, 0.2, 1, &[], Some(0), &mut Rng::new(7));
        assert_ne!(picks[0].candidate.album_id, 0, "az előző szám albuma sem jön rögtön");
        for w in picks.windows(2) {
            assert_ne!(w[0].candidate.album_id, w[1].candidate.album_id);
        }
    }

    #[test]
    fn smooth_order_follows_tempo() {
        let picks: Vec<Pick> = [(1, 70.0), (2, 160.0), (3, 72.0), (4, 100.0), (5, 74.0)]
            .into_iter()
            .map(|(id, bpm)| Pick { candidate: cand(id, id, "a", bpm, "8A"), score: 1.0 })
            .collect();
        let order: Vec<i64> = smooth_order(picks).iter().map(|p| p.candidate.track_id).collect();
        assert_eq!(order[..3], [1, 3, 5]);
    }

    #[test]
    fn reasons_and_moods() {
        let mut a = cand(1, 1, "a", 92.0, "8A");
        a.energy = Some(0.2);
        a.relaxed = Some(0.9);
        let mut b = a.clone();
        b.track_id = 2;
        b.bpm = Some(94.0);
        b.plays = 0;
        let prefs = Prefs { discovery: 0.8, strictness: 0.5, artist_window: 3 };
        let r = Reference::of(&a);
        assert_eq!(a.dominant_mood(), Some(Mood::Calm));
        assert_eq!(reasons(&b, &r, &prefs), ["tempo", "key", "mood:calm"]);
        b.bpm = Some(150.0);
        b.camelot = Some("3B".into());
        b.energy = Some(0.9);
        b.party = Some(0.9);
        assert_eq!(reasons(&b, &r, &prefs), ["rare"]);
    }

    #[test]
    fn prefs_and_vectors() {
        let s = Settings { recommend_discovery: 100, recommend_strictness: 0, recommend_artist_spacing: 0, ..Default::default() };
        let p = Prefs::from_settings(&s);
        assert_eq!((p.discovery, p.artist_window), (1.0, 1));
        assert!(p.temperature() > 0.2);
        assert_eq!(parse_vector("[1,2.5,-3]"), [1.0, 2.5, -3.0]);
        let c = centroid(&[(vec![1.0, 0.0], 1.0), (vec![0.0, 1.0], 3.0)]).unwrap();
        assert!((c[0] - 0.316).abs() < 0.01 && (c[1] - 0.949).abs() < 0.01);
        assert_eq!(vector_text(&[0.5, -1.0]), "[0.500000,-1.000000]");
    }

    #[test]
    fn daily_mixes_are_stable_and_disjoint() {
        let cands: Vec<Candidate> = (0..200)
            .map(|i| {
                let mut c = cand(i, i / 4, &format!("artist{}", i % 15), 80.0 + (i % 60) as f32, "8A");
                c.energy = Some((i % 10) as f32 / 10.0);
                c.relaxed = Some(((i * 7) % 10) as f32 / 10.0);
                c.similarity = 0.5;
                c
            })
            .collect();
        let names: HashMap<i64, String> = cands.iter().map(|c| (c.track_id, c.artist.clone())).collect();
        let prefs = Prefs { discovery: 0.4, strictness: 0.6, artist_window: 4 };
        let day = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let a = daily_mixes(&cands, &names, &prefs, 1, day);
        let b = daily_mixes(&cands, &names, &prefs, 1, day);
        assert_eq!(a.len(), 4);
        assert_eq!(a.iter().map(|m| &m.track_ids).collect::<Vec<_>>(), b.iter().map(|m| &m.track_ids).collect::<Vec<_>>());
        let all: Vec<i64> = a.iter().flat_map(|m| m.track_ids.clone()).collect();
        assert_eq!(all.len(), all.iter().collect::<HashSet<_>>().len(), "egy szám csak egy mixbe kerül");
        let other = daily_mixes(&cands, &names, &prefs, 1, day.succ_opt().unwrap());
        assert_ne!(a[0].track_ids, other[0].track_ids, "másnap új mix");
        assert_eq!(mix_day(Local.with_ymd_and_hms(2026, 12, 12, 3, 59, 0).unwrap()), NaiveDate::from_ymd_opt(2026, 12, 11).unwrap());
    }

    #[test]
    fn small_alike_library_still_gets_four_mixes() {
        let cands: Vec<Candidate> = (0..40)
            .map(|i| {
                let mut c = cand(i, i / 2, &format!("a{}", i % 9), 100.0, "8A");
                c.energy = Some(0.3 + (i % 3) as f32 * 0.001);
                c.similarity = 0.5;
                c
            })
            .collect();
        let names = HashMap::new();
        let prefs = Prefs { discovery: 0.4, strictness: 0.6, artist_window: 2 };
        let mixes = daily_mixes(&cands, &names, &prefs, 3, NaiveDate::from_ymd_opt(2026, 12, 12).unwrap());
        assert_eq!(mixes.len(), 4);
        assert!(mixes.iter().all(|m| m.track_ids.len() >= MIX_MIN));
    }

    use chrono::TimeZone;
}
