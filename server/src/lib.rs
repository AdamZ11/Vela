//! # Vela-szerver
//!
//! - [`config`] – beállítások környezeti változókból
//! - [`auth`] – felhasználók, jelszavak, munkamenetek
//! - [`scan`] – a zenetár szkennelése: mappák bejárása, címkék, borítók, albumverziók
//! - [`covers`] – borítóképek és bélyegképek
//! - [`lyrics`] – dalszövegek: `.lrc`, beágyazott címke, LRCLIB
//! - [`metadata`] – online metaadatok: MusicBrainz, Cover Art Archive
//! - [`artist_info`] – előadói adatok: MusicBrainz, Wikipédia-leírás és -kép
//! - [`edits`] – az adminban javított album- és számadatok
//! - [`settings`] – a webes adminban állítható szerverbeállítások
//! - [`pair`] – párosítás: belépés egy bejelentkezett eszköz kódjával
//! - [`transcode`] – átkódolás a lejátszáshoz (ffmpeg)
//! - [`mdns`] – hirdetés a helyi hálózaton
//! - [`api`] – a HTTP API (axum) és az OpenAPI leírása
//! - [`text`] – normalizálás (ékezetfüggetlen keresés) és formátumfeliratok
//! - [`update`] – a szerver frissítése a GitHub-kiadásokból
//! - [`frissito`] – a Docker-frissítő segédtároló (`vela-server frissito`)

pub mod analysis;
pub mod api;
pub mod artist_info;
pub mod automix;
pub mod auth;
pub mod config;
pub mod covers;
pub mod edits;
pub mod frissito;
pub mod lyrics;
pub mod mdns;
pub mod metadata;
pub mod pair;
pub mod recommend;
pub mod remote;
pub mod scan;
pub mod settings;
pub mod text;
pub mod transcode;
pub mod update;
pub mod video;
pub mod waveform;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Kapcsolódás az adatbázishoz (induláskor a konténere még készülhet: 60 mp-ig próbálkozik),
/// és a séma frissítése.
pub async fn connect(url: &str) -> anyhow::Result<PgPool> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let pool = loop {
        match PgPoolOptions::new().max_connections(16).connect(url).await {
            Ok(pool) => break pool,
            Err(e) if Instant::now() < deadline => {
                tracing::warn!("az adatbázis még nem érhető el ({e}); újra 2 mp múlva");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(e) => return Err(e).context("nem sikerült kapcsolódni az adatbázishoz"),
        }
    };
    MIGRATOR.run(&pool).await.context("az adatbázis-séma frissítése nem sikerült")?;
    Ok(pool)
}

/// Az [`app`] beállításai.
#[derive(Debug)]
pub struct Options {
    pub name: String,
    pub scan_threads: usize,
    /// A napi szkennelés ideje (csak kijelzéshez; az ütemezést a [`scan::run_daily`] végzi).
    pub scan_at: Option<chrono::NaiveTime>,
    /// Az első admin beállítókódja, ha még nincs felhasználó ([`auth::prepare_setup`]).
    pub setup: Option<auth::Setup>,
    /// A webes admin felület fájljai.
    pub web_dir: Option<PathBuf>,
    /// Az átkódoló, ha van megfelelő ffmpeg ([`transcode::Transcoder::detect`]).
    pub transcoder: Option<Arc<transcode::Transcoder>>,
    /// Az LRCLIB címe az online dalszövegekhez (`VELA_LRCLIB_URL`).
    pub lrclib_url: String,
    /// A MusicBrainz címe az online metaadatokhoz (`VELA_MUSICBRAINZ_URL`).
    pub musicbrainz_url: String,
    /// A Cover Art Archive címe a borítókhoz (`VELA_COVERART_URL`).
    pub coverart_url: String,
    /// A Wikidata címe az előadói adatokhoz (`VELA_WIKIDATA_URL`).
    pub wikidata_url: String,
    /// A Wikipédia címe `{lang}` helyőrzővel (`VELA_WIKIPEDIA_URL`).
    pub wikipedia_url: String,
    /// Az elemző tokenje ([`analysis::prepare_token`]); `None`: az elemző végpontjai zárva.
    pub analyzer_token: Option<String>,
    /// A szerver frissítése ([`update::Updater`]); alapból kikapcsolva.
    pub updater: Arc<update::Updater>,
    /// Az ffmpeg és az ffprobe a videókhoz (`VELA_FFMPEG`, `VELA_FFPROBE`).
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    /// Az adatmappa (a videók kivont hangsávjainak).
    pub data_dir: PathBuf,
    /// Induláskor feldolgozza-e a videómappákat.
    pub video_scan_on_start: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            name: "Vela".into(),
            scan_threads: 2,
            scan_at: None,
            setup: None,
            web_dir: None,
            transcoder: None,
            lrclib_url: config::DEFAULT_LRCLIB_URL.into(),
            musicbrainz_url: config::DEFAULT_MUSICBRAINZ_URL.into(),
            coverart_url: config::DEFAULT_COVERART_URL.into(),
            wikidata_url: config::DEFAULT_WIKIDATA_URL.into(),
            wikipedia_url: config::DEFAULT_WIKIPEDIA_URL.into(),
            analyzer_token: None,
            updater: Arc::new(update::Updater::default()),
            ffmpeg: None,
            ffprobe: None,
            data_dir: PathBuf::from("data"),
            video_scan_on_start: false,
        }
    }
}

/// Az alkalmazás összerakása: állapot és útvonalak.
pub fn app(pool: PgPool, covers: Arc<covers::CoverStore>, opts: Options) -> (axum::Router, Arc<scan::Scanner>) {
    let scanner = scan::Scanner::new(pool.clone(), covers.clone(), opts.scan_threads);
    let musicbrainz = Arc::new(metadata::MusicBrainz::new(&opts.musicbrainz_url, &opts.coverart_url));
    let state = api::AppState {
        pool: pool.clone(),
        scanner: scanner.clone(),
        covers: covers.clone(),
        auth: Arc::new(auth::Auth::new(opts.setup)),
        started: Instant::now(),
        name: opts.name.into(),
        scan_at: opts.scan_at,
        web: opts.web_dir.map(|dir| Arc::new(api::web::WebUi::new(dir))),
        pairing: Arc::new(pair::Pairing::new()),
        transcoder: opts.transcoder,
        lrclib: Arc::new(lyrics::Lrclib::new(&opts.lrclib_url)),
        musicbrainz: musicbrainz.clone(),
        wiki: Arc::new(artist_info::Wiki::new(&opts.wikidata_url, &opts.wikipedia_url)),
        artist_info_lock: Arc::new(tokio::sync::Mutex::new(())),
        analyzer: Arc::new(analysis::Analyzer::new(opts.analyzer_token)),
        mixes: Arc::new(recommend::MixCache::default()),
        connect: Arc::new(remote::Hub::default()),
        updater: opts.updater,
        waveforms: Arc::new(waveform::Waveforms::new(opts.ffmpeg.clone(), &opts.data_dir)),
        videos: video::VideoLibrary::new(pool.clone(), covers.clone(), musicbrainz.clone(), opts.ffmpeg, opts.ffprobe, &opts.data_dir),
    };
    if opts.video_scan_on_start && state.videos.available().is_ok() {
        state.videos.start();
    }
    (api::router(state), scanner)
}
