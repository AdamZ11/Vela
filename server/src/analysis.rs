//! Zeneelemzés: a munka kiosztása az elemzőnek, az eredmények tárolása, az állapot.
//!
//! Az elemző (`analyzer/`, Python + Essentia, külön konténer) a szerver API-ján kér munkát
//! (`/api/analyzer/…`), a hangfájlt is innen tölti le, és ide küldi vissza az eredményt. Így
//! nem kell neki a zenei mappa, és másik gépen is futhat. Saját tokennel azonosítja magát:
//! `VELA_ANALYZER_TOKEN`, vagy ha ez nincs megadva, a szerver adatmappájában lévő
//! `analyzer-token` fájl tartalma (a compose a `data` kötetet csak olvasásra adja oda).
//!
//! Két szakasz van, külön verzióval (lásd a `0006_elemzes.sql` migrációt): előbb az egész
//! zenetár átmegy a gyors jelfeldolgozáson (`signal`), utána a lassú gépi tanuláson (`model`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

use anyhow::Context;
use chrono::{DateTime, NaiveTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;

use crate::auth;
use crate::settings::Settings;

pub const SIGNAL: &str = "signal";
pub const MODEL: &str = "model";

/// Ennyi perc után egy kiosztott, de be nem fejezett munka újra kiosztható.
const CLAIM_TIMEOUT_MINUTES: i32 = 30;
/// Ennyi ideig számít „lejátszás közbennek” egy hangfájl-kérés (másodperc).
const PLAYBACK_WINDOW: i64 = 10 * 60;
/// Az elemző ennyi ideig számít elérhetőnek az utolsó jelentkezése után (másodperc).
const WORKER_TIMEOUT: i64 = 3 * 60;
/// Várakozáskor legfeljebb ennyi idő múlva jelentkezzen újra az elemző (másodperc): így a
/// beállítások változását hamar észreveszi.
const MAX_RETRY: u64 = 300;
/// Éjszakai elemzés: 01:00-tól 06:00-ig.
pub const NIGHT_START: u32 = 1;
pub const NIGHT_END: u32 = 6;

/// Miért nem kap most munkát az elemző.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Wait {
    /// Az admin szüneteltette.
    Paused,
    /// Csak éjszaka fut (01:00–06:00).
    Night,
    /// Valaki épp zenét hallgat: nem áll meg, csak lassít (egyszerre egy szám).
    Playback,
}

/// Az elemző verziói: a szakaszok verziója dönti el, mi kerül újra sorra.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerVersion {
    /// A jelfeldolgozás verziója (≥ 1).
    pub signal: i32,
    /// A gépi tanulás verziója (≥ 1).
    pub model: i32,
    /// Kiírható változat, pl. `1.0 (Essentia 2.1b6)`.
    pub label: String,
}

/// Egy elemző, ahogy legutóbb jelentkezett.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerInfo {
    pub name: String,
    pub version: String,
    /// Párhuzamosan elemzett számok.
    pub threads: u32,
    pub last_seen_at: DateTime<Utc>,
    /// Amiért legutóbb nem kapott munkát (ha nem kapott).
    pub waiting: Option<Wait>,
}

pub struct Analyzer {
    token: Option<String>,
    /// Az utolsó hangfájl-kérés ideje (Unix-idő, másodperc; 0: még nem volt).
    last_playback: AtomicI64,
    workers: Mutex<HashMap<String, WorkerInfo>>,
    /// Az elemzők által jelentett legújabb szakaszverziók.
    versions: Mutex<(i32, i32)>,
}

impl Analyzer {
    /// `token`: amivel az elemző azonosítja magát; `None`: az elemző végpontjai zárva.
    pub fn new(token: Option<String>) -> Self {
        Self { token, last_playback: AtomicI64::new(0), workers: Mutex::default(), versions: Mutex::default() }
    }

    /// A kérésben kapott token az elemzőé-e (időben állandó összehasonlítás).
    pub fn check(&self, token: &str) -> bool {
        self.token.as_deref().is_some_and(|t| auth::same(t.as_bytes(), token.trim().as_bytes()))
    }

    /// Hangfájl-kérés történt (lejátszás).
    pub fn playback(&self) {
        self.last_playback.store(Utc::now().timestamp(), Ordering::Relaxed);
    }

    fn playing(&self, now: DateTime<Utc>) -> bool {
        let last = self.last_playback.load(Ordering::Relaxed);
        last > 0 && now.timestamp() - last < PLAYBACK_WINDOW
    }

    /// Kell-e most várnia az elemzőnek, és ha igen, miért és mennyi ideig. Lejátszás közben nem
    /// vár, csak lassít: lásd [`Analyzer::slowed`].
    pub fn wait(&self, settings: &Settings, local: NaiveTime) -> Option<(Wait, u64)> {
        if settings.analysis_paused {
            return Some((Wait::Paused, 60));
        }
        if settings.analysis_night_only
            && let Some(secs) = until_night(local)
        {
            return Some((Wait::Night, secs.min(MAX_RETRY)));
        }
        None
    }

    /// Lassítson-e az elemző (egyszerre egy szám), mert valaki az utolsó 10 percben zenét hallgatott.
    pub fn slowed(&self, settings: &Settings, now: DateTime<Utc>) -> bool {
        !settings.analysis_during_playback && self.playing(now)
    }

    /// Az elemző jelentkezett (munkát kér).
    pub fn seen(&self, name: &str, version: &WorkerVersion, threads: u32, waiting: Option<Wait>) {
        let mut v = self.versions.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *v = (v.0.max(version.signal), v.1.max(version.model));
        drop(v);
        let info = WorkerInfo { name: name.to_owned(), version: version.label.clone(), threads, last_seen_at: Utc::now(), waiting };
        self.workers.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(name.to_owned(), info);
    }

    /// Az utóbbi percekben jelentkezett elemzők.
    pub fn workers(&self, now: DateTime<Utc>) -> Vec<WorkerInfo> {
        let mut w: Vec<WorkerInfo> = self
            .workers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .filter(|w| (now - w.last_seen_at).num_seconds() < WORKER_TIMEOUT)
            .cloned()
            .collect();
        w.sort_by(|a, b| a.name.cmp(&b.name));
        w
    }

    fn reported_versions(&self) -> (i32, i32) {
        *self.versions.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Hány másodperc van még az éjszakai sáv kezdetéig; `None`, ha most éjszaka van.
pub fn until_night(now: NaiveTime) -> Option<u64> {
    if (NIGHT_START..NIGHT_END).contains(&now.hour()) {
        return None;
    }
    let start = NaiveTime::from_hms_opt(NIGHT_START, 0, 0).expect("érvényes időpont");
    let secs = (start - now).num_seconds();
    Some(u64::try_from(if secs <= 0 { secs + 86_400 } else { secs }).unwrap_or(0))
}

/// Az elemző tokenje: `VELA_ANALYZER_TOKEN`, különben az adatmappa `analyzer-token` fájlja
/// (ha nincs, létrehozza).
pub fn prepare_token(data_dir: &Path, from_env: Option<String>) -> anyhow::Result<String> {
    if let Some(t) = from_env.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) {
        return Ok(t);
    }
    let file = data_dir.join("analyzer-token");
    if let Ok(t) = std::fs::read_to_string(&file)
        && !t.trim().is_empty()
    {
        return Ok(t.trim().to_owned());
    }
    let token = auth::new_token();
    std::fs::create_dir_all(data_dir)?;
    std::fs::write(&file, format!("{token}\n")).with_context(|| format!("{} nem írható", file.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Az elemző konténere ugyanazzal a felhasználóval fut, és csak olvassa.
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640))?;
    }
    Ok(token)
}

/// A hangnem Camelot-jelölése (a keveréshez): pl. A-moll → `8A`, C-dúr → `8B`.
pub fn camelot(tonic: &str, scale: &str) -> Option<String> {
    let pc = pitch_class(tonic)?;
    let (pc, letter) = match scale.trim().to_ascii_lowercase().as_str() {
        "major" => (pc, 'B'),
        // A párhuzamos dúr száma.
        "minor" => ((pc + 3) % 12, 'A'),
        _ => return None,
    };
    let n = (8 + 7 * pc) % 12;
    Some(format!("{}{letter}", if n == 0 { 12 } else { n }))
}

fn pitch_class(tonic: &str) -> Option<u32> {
    let mut chars = tonic.trim().chars();
    let base = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let shift: i32 = match chars.as_str() {
        "" => 0,
        "#" | "♯" => 1,
        "b" | "♭" => -1,
        _ => return None,
    };
    u32::try_from((base + shift).rem_euclid(12)).ok()
}

/// Egy Discogs-stílus („Electronic---House”) műfajra és stílusra bontva.
pub fn split_style(label: &str) -> (String, String) {
    match label.split_once("---") {
        Some((genre, style)) => (genre.trim().to_owned(), style.trim().to_owned()),
        None => (label.trim().to_owned(), String::new()),
    }
}

/// Egy kiosztott munka.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub track_id: i64,
    /// `signal` vagy `model`.
    pub stage: String,
    /// A fájl állapota: az eredménnyel együtt vissza kell küldeni.
    pub file_size: i64,
    pub modified_at: DateTime<Utc>,
    pub duration_ms: Option<i64>,
    /// A fájl neve (a naplóhoz); a tartalom a `/api/analyzer/tracks/{id}/file` címen.
    pub file_name: String,
}

/// Munka kiosztása: előbb a jelfeldolgozás, ha abból már nincs, a gépi tanulás.
pub async fn claim(pool: &PgPool, worker: &str, version: &WorkerVersion, max: i64) -> sqlx::Result<Vec<Job>> {
    let mut ids = claim_signal(pool, worker, version.signal, max).await?;
    if ids.is_empty() {
        ids = claim_model(pool, worker, version.model, max).await?;
    }
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let stage = ids[0].1;
    let only: Vec<i64> = ids.iter().map(|(id, _)| *id).collect();
    let rows = sqlx::query!("SELECT id, path, file_size, modified_at, duration_ms FROM tracks WHERE id = ANY($1) ORDER BY id", &only)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| Job {
            track_id: r.id,
            stage: stage.to_owned(),
            file_size: r.file_size,
            modified_at: r.modified_at,
            duration_ms: r.duration_ms,
            file_name: Path::new(&r.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        })
        .collect())
}

async fn claim_signal(pool: &PgPool, worker: &str, version: i32, max: i64) -> sqlx::Result<Vec<(i64, &'static str)>> {
    let ids = sqlx::query_scalar!(
        r#"WITH picked AS (
               SELECT t.id FROM tracks t
               LEFT JOIN track_analysis a ON a.track_id = t.id
               WHERE (a.track_id IS NULL OR a.file_size <> t.file_size OR a.modified_at <> t.modified_at OR a.signal_version < $1)
                 AND NOT EXISTS (SELECT 1 FROM analysis_claims c
                                 WHERE c.track_id = t.id AND c.stage = 'signal' AND c.claimed_at > now() - make_interval(mins => $3))
               ORDER BY t.id
               LIMIT $2
               FOR UPDATE OF t SKIP LOCKED
           )
           INSERT INTO analysis_claims (track_id, stage, worker)
           SELECT id, 'signal', $4 FROM picked
           ON CONFLICT (track_id, stage) DO UPDATE SET worker = EXCLUDED.worker, claimed_at = now()
           RETURNING track_id"#,
        version,
        max,
        CLAIM_TIMEOUT_MINUTES,
        worker
    )
    .fetch_all(pool)
    .await?;
    Ok(ids.into_iter().map(|id| (id, SIGNAL)).collect())
}

async fn claim_model(pool: &PgPool, worker: &str, version: i32, max: i64) -> sqlx::Result<Vec<(i64, &'static str)>> {
    let ids = sqlx::query_scalar!(
        r#"WITH picked AS (
               SELECT t.id FROM tracks t
               JOIN track_analysis a ON a.track_id = t.id
               WHERE a.signal_version > 0 AND a.signal_error IS NULL
                 AND a.file_size = t.file_size AND a.modified_at = t.modified_at
                 AND a.model_version < $1
                 AND NOT EXISTS (SELECT 1 FROM analysis_claims c
                                 WHERE c.track_id = t.id AND c.stage = 'model' AND c.claimed_at > now() - make_interval(mins => $3))
               ORDER BY t.id
               LIMIT $2
               FOR UPDATE OF t SKIP LOCKED
           )
           INSERT INTO analysis_claims (track_id, stage, worker)
           SELECT id, 'model', $4 FROM picked
           ON CONFLICT (track_id, stage) DO UPDATE SET worker = EXCLUDED.worker, claimed_at = now()
           RETURNING track_id"#,
        version,
        max,
        CLAIM_TIMEOUT_MINUTES,
        worker
    )
    .fetch_all(pool)
    .await?;
    Ok(ids.into_iter().map(|id| (id, MODEL)).collect())
}

/// A jelfeldolgozás eredménye.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct SignalResult {
    pub version: i32,
    /// A munkával kapott fájlállapot.
    pub file_size: i64,
    pub modified_at: Option<DateTime<Utc>>,
    /// Ha az elemzés nem sikerült: miért (a többi mező ilyenkor üres).
    pub error: Option<String>,
    /// Az elemzés ideje (másodperc).
    pub seconds: Option<f32>,
    pub bpm: Option<f32>,
    pub bpm_confidence: Option<f32>,
    /// Az ütemek ideje másodpercben.
    pub beats: Vec<f32>,
    /// Pl. `A`, `F#`, `Bb`.
    pub key_tonic: Option<String>,
    /// `major` vagy `minor`.
    pub key_scale: Option<String>,
    pub key_strength: Option<f32>,
    pub loudness_lufs: Option<f32>,
    pub loudness_range: Option<f32>,
    pub true_peak_db: Option<f32>,
    pub intro_end_ms: Option<i32>,
    pub outro_start_ms: Option<i32>,
    /// Csak az első 20 percet elemezte.
    pub partial: bool,
}

/// A gépi tanulás eredménye.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct ModelResult {
    pub version: i32,
    pub file_size: i64,
    pub modified_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
    pub seconds: Option<f32>,
    /// 0–1: nyugodt → pörgős.
    pub energy: Option<f32>,
    /// 0–1: borongós → derűs.
    pub valence: Option<f32>,
    pub danceability: Option<f32>,
    /// Hangulatok 0–1 között: `happy`, `sad`, `relaxed`, `aggressive`, `party`.
    pub moods: HashMap<String, f32>,
    /// A legvalószínűbb Discogs-stílusok (pl. `Electronic---House`), csökkenő sorrendben.
    pub styles: Vec<StyleScore>,
    /// Hasonlósági ujjlenyomat: 512 szám.
    pub embedding: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct StyleScore {
    pub label: String,
    pub score: f32,
}

pub const EMBEDDING_DIM: usize = 512;

/// Mi a baj az eredménnyel (`None`: rendben).
pub fn check_signal(r: &SignalResult) -> Option<&'static str> {
    if r.version < 1 || r.modified_at.is_none() {
        return Some("hiányzik a verzió vagy a fájl állapota");
    }
    let finite = [r.bpm, r.bpm_confidence, r.key_strength, r.loudness_lufs, r.loudness_range, r.true_peak_db, r.seconds];
    if finite.iter().flatten().any(|v| !v.is_finite()) || r.beats.iter().any(|b| !b.is_finite() || *b < 0.0) {
        return Some("érvénytelen szám az eredményben");
    }
    if r.bpm.is_some_and(|b| !(20.0..=400.0).contains(&b)) {
        return Some("a tempó 20 és 400 BPM közé essen");
    }
    if r.beats.len() > 50_000 {
        return Some("túl sok ütem");
    }
    None
}

pub fn check_model(r: &ModelResult) -> Option<&'static str> {
    if r.version < 1 || r.modified_at.is_none() {
        return Some("hiányzik a verzió vagy a fájl állapota");
    }
    if r.error.is_none() && r.embedding.len() != EMBEDDING_DIM {
        return Some("a hasonlósági ujjlenyomat 512 számból áll");
    }
    let mut values: Vec<f32> = [r.energy, r.valence, r.danceability].into_iter().flatten().collect();
    values.extend(r.moods.values().copied().chain(r.styles.iter().map(|s| s.score)));
    if values.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
        return Some("a hangulat- és műfajértékek 0 és 1 közé essenek");
    }
    if r.embedding.iter().any(|v| !v.is_finite()) || r.moods.len() > 16 || r.styles.len() > 20 {
        return Some("érvénytelen ujjlenyomat vagy túl sok érték");
    }
    None
}

/// A jelfeldolgozás eredményének mentése. Hamis, ha a szám már nincs meg.
pub async fn save_signal(pool: &PgPool, track_id: i64, r: &SignalResult) -> sqlx::Result<bool> {
    let camelot = r.key_tonic.as_deref().zip(r.key_scale.as_deref()).and_then(|(t, s)| camelot(t, s));
    let error = r.error.as_deref().map(|e| e.chars().take(500).collect::<String>());
    let mut tx = pool.begin().await?;
    let saved = sqlx::query!(
        "INSERT INTO track_analysis (track_id, file_size, modified_at, signal_version, signal_at, signal_error, signal_seconds,
             bpm, bpm_confidence, beats, key_tonic, key_scale, key_strength, camelot, loudness_lufs, loudness_range,
             true_peak_db, intro_end_ms, outro_start_ms, partial)
         SELECT id, $2, $3, $4, now(), $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19 FROM tracks WHERE id = $1
         ON CONFLICT (track_id) DO UPDATE SET
             -- Ha közben a fájl megváltozott, a gépi tanulás is újra sorra kerül.
             model_version = CASE WHEN track_analysis.file_size <> EXCLUDED.file_size OR track_analysis.modified_at <> EXCLUDED.modified_at
                                  THEN 0 ELSE track_analysis.model_version END,
             file_size = EXCLUDED.file_size, modified_at = EXCLUDED.modified_at, signal_version = EXCLUDED.signal_version,
             signal_at = now(), signal_error = EXCLUDED.signal_error, signal_seconds = EXCLUDED.signal_seconds,
             bpm = EXCLUDED.bpm, bpm_confidence = EXCLUDED.bpm_confidence, beats = EXCLUDED.beats,
             key_tonic = EXCLUDED.key_tonic, key_scale = EXCLUDED.key_scale, key_strength = EXCLUDED.key_strength,
             camelot = EXCLUDED.camelot, loudness_lufs = EXCLUDED.loudness_lufs, loudness_range = EXCLUDED.loudness_range,
             true_peak_db = EXCLUDED.true_peak_db, intro_end_ms = EXCLUDED.intro_end_ms,
             outro_start_ms = EXCLUDED.outro_start_ms, partial = EXCLUDED.partial",
        track_id,
        r.file_size,
        r.modified_at.unwrap_or_default(),
        r.version,
        error,
        r.seconds,
        r.bpm,
        r.bpm_confidence,
        &r.beats,
        r.key_tonic,
        r.key_scale,
        r.key_strength,
        camelot,
        r.loudness_lufs,
        r.loudness_range,
        r.true_peak_db,
        r.intro_end_ms,
        r.outro_start_ms,
        r.partial
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query!("DELETE FROM analysis_claims WHERE track_id = $1 AND stage = 'signal'", track_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(saved > 0)
}

/// A gépi tanulás eredményének mentése. Hamis, ha a szám vagy a fájl azóta megváltozott (ilyenkor
/// az eredmény elavult, újra sorra kerül).
pub async fn save_model(pool: &PgPool, track_id: i64, r: &ModelResult) -> sqlx::Result<bool> {
    let error = r.error.as_deref().map(|e| e.chars().take(500).collect::<String>());
    let moods = (!r.moods.is_empty()).then(|| serde_json::to_value(&r.moods).expect("JSON"));
    let genres = (!r.styles.is_empty()).then(|| {
        serde_json::Value::Array(
            r.styles
                .iter()
                .take(5)
                .map(|s| {
                    let (genre, style) = split_style(&s.label);
                    serde_json::json!({ "genre": genre, "style": style, "score": s.score })
                })
                .collect(),
        )
    });
    let embedding = (r.embedding.len() == EMBEDDING_DIM).then(|| format!("[{}]", r.embedding.iter().map(f32::to_string).collect::<Vec<_>>().join(",")));
    let mut tx = pool.begin().await?;
    let saved = sqlx::query!(
        "UPDATE track_analysis SET model_version = $4, model_at = now(), model_error = $5, model_seconds = $6, energy = $7,
             valence = $8, danceability = $9, moods = $10, genres = $11, embedding = $12::text::vector
         WHERE track_id = $1 AND file_size = $2 AND modified_at = $3",
        track_id,
        r.file_size,
        r.modified_at.unwrap_or_default(),
        r.version,
        error,
        r.seconds,
        r.energy,
        r.valence,
        r.danceability,
        moods,
        genres,
        embedding
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query!("DELETE FROM analysis_claims WHERE track_id = $1 AND stage = 'model'", track_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(saved > 0)
}

/// Egy szakasz állása.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StageProgress {
    /// Elkészült (a legújabb verzióval, a fájl mostani állapotára).
    pub done: i64,
    /// Nem sikerült (pl. olvashatatlan fájl); újraelemzésig nem kerül sorra.
    pub failed: i64,
    pub pending: i64,
    /// Átlagos idő számonként (másodperc), az utóbbi elemzések alapján.
    pub seconds_per_track: Option<f32>,
}

/// Az egyes jellemzőkből ennyi szám adata van meg.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FeatureCounts {
    pub tempo: i64,
    pub key: i64,
    pub loudness: i64,
    pub mood: i64,
    pub genre: i64,
    pub similarity: i64,
}

/// Mit csinál most az elemzés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisState {
    /// Nincs elérhető elemző (nem fut a konténer, vagy nem éri el a szervert).
    NoWorker,
    Running,
    /// Vár: lásd a `waiting` mezőt.
    Waiting,
    /// Minden szám elkészült.
    Done,
}

/// A zeneelemzés állapota.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisStatus {
    pub state: AnalysisState,
    /// Amiért most nem fut (szüneteltetve, csak éjszaka, lejátszás közben).
    pub waiting: Option<Wait>,
    pub tracks: i64,
    pub signal: StageProgress,
    pub model: StageProgress,
    pub features: FeatureCounts,
    /// A hátralévő idő becslése (másodperc), ha van mire alapozni.
    pub eta_seconds: Option<i64>,
    pub workers: Vec<WorkerInfo>,
}

/// Az elemzés állása.
pub async fn status(pool: &PgPool, analyzer: &Analyzer, settings: &Settings, now: DateTime<Utc>, local: NaiveTime) -> sqlx::Result<AnalysisStatus> {
    let (reported_signal, reported_model) = analyzer.reported_versions();
    let r = sqlx::query!(
        r#"WITH cur AS (
               SELECT GREATEST($1::int, COALESCE(max(signal_version), 0), 1) AS sv,
                      GREATEST($2::int, COALESCE(max(model_version), 0), 1) AS mv
               FROM track_analysis
           ), fresh AS (
               SELECT a.* FROM track_analysis a JOIN tracks t ON t.id = a.track_id
               WHERE a.file_size = t.file_size AND a.modified_at = t.modified_at
           )
           SELECT
               (SELECT count(*) FROM tracks) AS "tracks!",
               count(*) FILTER (WHERE signal_version >= cur.sv AND signal_error IS NULL) AS "signal_done!",
               count(*) FILTER (WHERE signal_version >= cur.sv AND signal_error IS NOT NULL) AS "signal_failed!",
               count(*) FILTER (WHERE signal_error IS NULL AND model_version >= cur.mv AND model_error IS NULL) AS "model_done!",
               count(*) FILTER (WHERE signal_error IS NOT NULL OR (model_version >= cur.mv AND model_error IS NOT NULL)) AS "model_failed!",
               count(bpm) AS "tempo!", count(camelot) AS "key!", count(loudness_lufs) AS "loudness!",
               count(energy) AS "mood!", count(genres) AS "genre!", count(embedding) AS "similarity!"
           FROM cur LEFT JOIN fresh ON true
           GROUP BY cur.sv, cur.mv"#,
        reported_signal,
        reported_model
    )
    .fetch_one(pool)
    .await?;
    let speed = sqlx::query!(
        r#"SELECT
               (SELECT avg(s)::real FROM (SELECT signal_seconds AS s FROM track_analysis WHERE signal_seconds IS NOT NULL ORDER BY signal_at DESC LIMIT 200) x) AS signal,
               (SELECT avg(s)::real FROM (SELECT model_seconds AS s FROM track_analysis WHERE model_seconds IS NOT NULL ORDER BY model_at DESC LIMIT 200) y) AS model"#
    )
    .fetch_one(pool)
    .await?;

    let signal = StageProgress {
        done: r.signal_done,
        failed: r.signal_failed,
        pending: (r.tracks - r.signal_done - r.signal_failed).max(0),
        seconds_per_track: speed.signal,
    };
    let model = StageProgress {
        done: r.model_done,
        failed: r.model_failed,
        pending: (r.tracks - r.model_done - r.model_failed).max(0),
        seconds_per_track: speed.model,
    };
    let workers = analyzer.workers(now);
    let slowed = analyzer.slowed(settings, now);
    let threads: u32 = if slowed { 1 } else { workers.iter().map(|w| w.threads.max(1)).sum() };
    let eta_seconds = match (signal.seconds_per_track, model.seconds_per_track) {
        _ if threads == 0 => None,
        (Some(s), m) if signal.pending > 0 || model.pending > 0 => {
            // A gépi tanulás idejét, amíg nincs mérés, a jelfeldolgozásénak háromszorosára becsüli.
            let m = m.unwrap_or(s * 3.0);
            Some(((signal.pending as f32 * s + model.pending as f32 * m) / threads as f32).round() as i64)
        }
        _ => None,
    };
    let stopped = analyzer.wait(settings, local).map(|(w, _)| w);
    // Lejátszás közben fut tovább, csak lassabban: a `waiting` mező mutatja az okát.
    let waiting = stopped.or(slowed.then_some(Wait::Playback));
    let state = if signal.pending == 0 && model.pending == 0 {
        AnalysisState::Done
    } else if stopped.is_some() {
        AnalysisState::Waiting
    } else if workers.is_empty() {
        AnalysisState::NoWorker
    } else {
        AnalysisState::Running
    };
    Ok(AnalysisStatus {
        state,
        waiting,
        tracks: r.tracks,
        signal,
        model,
        features: FeatureCounts { tempo: r.tempo, key: r.key, loudness: r.loudness, mood: r.mood, genre: r.genre, similarity: r.similarity },
        eta_seconds,
        workers,
    })
}

/// Teljes újraelemzés: minden szám újra sorra kerül (a régi eredmények addig megmaradnak).
pub async fn reanalyze(pool: &PgPool) -> sqlx::Result<u64> {
    let mut tx = pool.begin().await?;
    let n = sqlx::query!("UPDATE track_analysis SET signal_version = 0, model_version = 0").execute(&mut *tx).await?.rows_affected();
    sqlx::query!("DELETE FROM analysis_claims").execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(n)
}

/// Egy pont a zenetár térképén.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapPoint {
    pub track_id: i64,
    /// 0–1: nyugodt → pörgős.
    pub energy: f32,
    /// 0–1: borongós → derűs.
    pub valence: f32,
    /// A legvalószínűbb Discogs-műfaj (pl. `Electronic`), ha van.
    pub genre: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GenreCount {
    pub genre: String,
    pub count: i64,
}

/// A zenetár térképe: energia és hangulat szerint.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryMap {
    /// Legfeljebb `limit` pont, mindig ugyanaz a minta (a térkép nem ugrál).
    pub points: Vec<MapPoint>,
    /// Hány számnak van helye a térképen.
    pub total: i64,
    /// A leggyakoribb műfajok az összes elemzett szám alapján.
    pub genres: Vec<GenreCount>,
}

pub async fn library_map(pool: &PgPool, limit: i64) -> sqlx::Result<LibraryMap> {
    let points = sqlx::query!(
        r#"SELECT a.track_id, a.energy AS "energy!", a.valence AS "valence!", a.genres -> 0 ->> 'genre' AS genre
           FROM track_analysis a JOIN tracks t ON t.id = a.track_id
           WHERE a.energy IS NOT NULL AND a.valence IS NOT NULL
           ORDER BY md5(a.track_id::text)
           LIMIT $1"#,
        limit
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| MapPoint { track_id: r.track_id, energy: r.energy, valence: r.valence, genre: r.genre })
    .collect();
    let total = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM track_analysis WHERE energy IS NOT NULL AND valence IS NOT NULL"#).fetch_one(pool).await?;
    let genres = sqlx::query!(
        r#"SELECT genres -> 0 ->> 'genre' AS "genre!", count(*) AS "count!" FROM track_analysis
           WHERE energy IS NOT NULL AND genres -> 0 ->> 'genre' IS NOT NULL
           GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 8"#
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| GenreCount { genre: r.genre, count: r.count })
    .collect();
    Ok(LibraryMap { points, total, genres })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camelot_wheel() {
        assert_eq!(camelot("A", "minor").as_deref(), Some("8A"));
        assert_eq!(camelot("C", "major").as_deref(), Some("8B"));
        assert_eq!(camelot("E", "major").as_deref(), Some("12B"));
        assert_eq!(camelot("F#", "minor").as_deref(), Some("11A"));
        assert_eq!(camelot("Gb", "minor").as_deref(), Some("11A"));
        assert_eq!(camelot("Bb", "major").as_deref(), Some("6B"));
        assert_eq!(camelot("Eb", "minor").as_deref(), Some("2A"));
        assert_eq!(camelot("C", "minor").as_deref(), Some("5A"));
        assert_eq!(camelot("H", "major"), None);
        assert_eq!(camelot("C", "dorian"), None);
    }

    #[test]
    fn night_window() {
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        assert_eq!(until_night(at(3, 0)), None);
        assert_eq!(until_night(at(0, 30)), Some(30 * 60));
        assert_eq!(until_night(at(6, 0)), Some(19 * 3600));
        assert_eq!(until_night(at(23, 0)), Some(2 * 3600));
    }

    #[test]
    fn waits_for_pause_and_night_slows_for_playback() {
        let a = Analyzer::new(Some("t".into()));
        let now = Utc::now();
        let day = NaiveTime::from_hms_opt(14, 0, 0).unwrap();
        let mut s = Settings::default();
        assert_eq!(a.wait(&s, day), None);
        a.playback();
        assert_eq!(a.wait(&s, day), None, "lejátszás közben nem vár");
        assert!(a.slowed(&s, now), "csak lassít");
        s.analysis_during_playback = true;
        assert!(!a.slowed(&s, now));
        s.analysis_night_only = true;
        assert_eq!(a.wait(&s, day), Some((Wait::Night, MAX_RETRY)));
        s.analysis_paused = true;
        assert_eq!(a.wait(&s, day).map(|w| w.0), Some(Wait::Paused));
    }

    #[test]
    fn splits_discogs_styles() {
        assert_eq!(split_style("Electronic---House"), ("Electronic".into(), "House".into()));
        assert_eq!(split_style("Folk, World, & Country---Bluegrass").0, "Folk, World, & Country");
        assert_eq!(split_style("Jazz"), ("Jazz".into(), String::new()));
    }

    #[test]
    fn checks_token() {
        assert!(Analyzer::new(Some("vela_abc".into())).check("vela_abc"));
        assert!(!Analyzer::new(Some("vela_abc".into())).check("vela_abd"));
        assert!(!Analyzer::new(None).check(""));
    }
}
