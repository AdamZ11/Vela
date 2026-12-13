//! A lejátszó: sor, vezérlés, események.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use flutter_rust_bridge::frb;
use vela_engine::Location;
use vela_engine::http::HttpOptions;
use vela_engine::output::OpenFormat;
use vela_engine::player::{Event, HoldPolicy, PlayState, Player, PlayerConfig};

use super::library::SourceFormat;
use crate::frb_generated::StreamSink;

/// A lejátszó állapota.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    /// Nincs mit játszani (még nincs betöltve, vagy leállítva).
    Stopped,
    Playing,
    Paused,
    /// A sor végére ért.
    Ended,
}

impl From<PlayState> for PlaybackState {
    fn from(s: PlayState) -> Self {
        match s {
            PlayState::Stopped => PlaybackState::Stopped,
            PlayState::Playing => PlaybackState::Playing,
            PlayState::Paused => PlaybackState::Paused,
            PlayState::Ended => PlaybackState::Ended,
        }
    }
}

/// Amilyen formátumban a kimenet (DAC) megnyílt.
#[derive(Debug, Clone)]
pub struct OutputFormat {
    /// Keret másodpercenként a kimeneten: PCM-nél a mintavétel, DoP-nál a hordozó PCM
    /// mintavétele (pl. 352 800), natív DSD-nél a DSD ráta nyolcada (bájt csatornánként).
    pub rate: u32,
    pub channels: u16,
    /// Bitek mintánként a pufferben (16, 24, 32).
    pub container_bits: u16,
    /// Ebből értékes bit.
    pub valid_bits: u16,
    /// DSD PCM keretekben (DoP).
    pub dop: bool,
    /// Natív DSD (ASIO DSD módban).
    pub native_dsd: bool,
    /// A rendszer keverőjén át megy (Android, bit-perfect USB nélkül): nem bit-perfect.
    pub shared: bool,
}

impl From<&OpenFormat> for OutputFormat {
    fn from(f: &OpenFormat) -> Self {
        Self {
            rate: f.rate,
            channels: f.channels,
            container_bits: f.format.container_bits,
            valid_bits: f.format.valid_bits,
            dop: f.dop,
            native_dsd: f.native_dsd,
            shared: f.shared,
        }
    }
}

/// A jelút bit-perfect állapota.
#[derive(Debug, Clone)]
pub struct PathVerdict {
    pub bit_perfect: bool,
    /// A chip szövege: „Bit-perfect”, vagy az okok „ · ”-tal elválasztva.
    pub chip_text: String,
    /// Miért nem bit-perfect (üres, ha az).
    pub reasons: Vec<String>,
}

/// Az esemény fajtája; a hozzá tartozó adatok az [`PlayerEvent`] mezőiben.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerEventKind {
    /// Elkezdődött egy szám: `index`, `path`, `source`, `output`, `verdict`, `secs` (kezdőpont).
    TrackStarted,
    /// Ugrás a szóló számon belül: `index`, `secs`.
    Seeked,
    /// Lejátszási pozíció: `index`, `secs`.
    Position,
    /// Állapotváltás: `state`.
    State,
    /// A kimenet megnyílt: `device`, `output`.
    DeviceOpened,
    /// A kimenet elengedve.
    DeviceReleased,
    /// Egy szám nem játszható: `index`, `path`, `message`; a következővel folytatja.
    TrackError,
    /// A kimenet hibája: `message`; a lejátszó szünetel.
    OutputError,
}

/// Egy lejátszó-esemény. A mezők közül csak a fajtához tartozók vannak kitöltve.
#[derive(Debug, Clone)]
pub struct PlayerEvent {
    pub kind: PlayerEventKind,
    pub index: Option<u32>,
    pub secs: Option<f64>,
    pub path: Option<String>,
    pub source: Option<SourceFormat>,
    pub output: Option<OutputFormat>,
    pub verdict: Option<PathVerdict>,
    pub state: Option<PlaybackState>,
    pub device: Option<String>,
    pub message: Option<String>,
}

impl PlayerEvent {
    fn new(kind: PlayerEventKind) -> Self {
        Self {
            kind,
            index: None,
            secs: None,
            path: None,
            source: None,
            output: None,
            verdict: None,
            state: None,
            device: None,
            message: None,
        }
    }

    pub(crate) fn from_engine(e: Event) -> Self {
        use PlayerEventKind as K;
        match e {
            Event::TrackStarted { track, output, verdict } => Self {
                index: Some(track.index as u32),
                path: Some(track.location.to_string()),
                source: Some(SourceFormat::of(&track.info)),
                output: Some((&output).into()),
                verdict: Some(PathVerdict {
                    bit_perfect: verdict.is_bit_perfect(),
                    chip_text: verdict.chip_text(),
                    reasons: verdict.reasons.iter().map(ToString::to_string).collect(),
                }),
                ..Self::new(K::TrackStarted)
            },
            Event::Seeked { index, secs } => Self { index: Some(index as u32), secs: Some(secs), ..Self::new(K::Seeked) },
            Event::Position { index, secs } => {
                Self { index: Some(index as u32), secs: Some(secs), ..Self::new(K::Position) }
            }
            Event::State(s) => Self { state: Some(s.into()), ..Self::new(K::State) },
            Event::DeviceOpened { device, format } => {
                Self { device: Some(device.name), output: Some((&format).into()), ..Self::new(K::DeviceOpened) }
            }
            Event::DeviceReleased => Self::new(K::DeviceReleased),
            Event::TrackError { index, location, message } => Self {
                index: Some(index as u32),
                path: Some(location.to_string()),
                message: Some(message),
                ..Self::new(K::TrackError)
            },
            Event::OutputError(message) => Self { message: Some(message), ..Self::new(K::OutputError) },
        }
    }
}

/// A lejátszó pillanatnyi állapota.
#[derive(Debug, Clone)]
pub struct PlayerStatus {
    pub state: PlaybackState,
    pub index: Option<u32>,
    pub position_secs: f64,
}

/// A lejátszó. Eldobáskor leáll és elengedi az eszközt.
#[frb(opaque)]
pub struct VelaPlayer {
    player: Player,
    events: Mutex<Option<Receiver<Event>>>,
}

/// Tartási idő ezredmásodpercben → szabály: negatív = örökre, 0 = azonnal elenged.
fn hold_policy(hold_ms: i64) -> HoldPolicy {
    match hold_ms {
        ms if ms < 0 => HoldPolicy::Forever,
        0 => HoldPolicy::ReleaseImmediately,
        ms => HoldPolicy::For(Duration::from_millis(ms as u64)),
    }
}

impl VelaPlayer {
    /// Új lejátszó a megadott kimeneti eszközön (azonosító vagy névrészlet; `None`: a Windows
    /// alapértelmezettje; `asio:<név>`: ASIO-meghajtó). Androidon: `None` → bit-perfect USB DAC,
    /// ha lehet (Android 14-től), egyébként a rendszer keverője; `android:mixer` → mindig a
    /// keverőn át. `hold_ms`: meddig tartsa meg a DAC-ot
    /// szünetben (negatív: örökre). `native_dsd`: ASIO-n a DSD natívan menjen, ha a meghajtó
    /// tudja (különben DoP).
    #[frb(sync)]
    pub fn open(device: Option<String>, hold_ms: i64, native_dsd: bool) -> anyhow::Result<VelaPlayer> {
        #[cfg(windows)]
        let backend: Arc<dyn vela_engine::output::OutputBackend> =
            vela_engine::output::backend_for(device, native_dsd);
        #[cfg(target_os = "android")]
        let backend: Arc<dyn vela_engine::output::OutputBackend> = {
            let _ = native_dsd;
            vela_engine::output::aaudio::backend(device)
        };
        #[cfg(not(any(windows, target_os = "android")))]
        let backend: Arc<dyn vela_engine::output::OutputBackend> = {
            let _ = (device, native_dsd);
            anyhow::bail!("Ezen a platformon még nincs kimenet.");
        };
        let config = PlayerConfig { hold: hold_policy(hold_ms), ..Default::default() };
        let (player, events) = Player::new(backend, config);
        Ok(VelaPlayer { player, events: Mutex::new(Some(events)) })
    }

    /// Az események folyama. Csak egyszer hívható; a folyam a lejátszó eldobásakor ér véget.
    pub fn events(&self, sink: StreamSink<PlayerEvent>) -> anyhow::Result<()> {
        let rx = self
            .events
            .lock()
            .map_err(|_| anyhow::anyhow!("zárolási hiba"))?
            .take()
            .ok_or_else(|| anyhow::anyhow!("Az eseményfolyam már fut."))?;
        std::thread::Builder::new().name("vela-esemenyek".into()).spawn(move || {
            for e in rx {
                if sink.add(PlayerEvent::from_engine(e)).is_err() {
                    break;
                }
            }
        })?;
        Ok(())
    }

    /// Új lejátszási sor; a `start`-adik számtól azonnal játszik. Egy elem helyi fájl útja
    /// vagy a szerver stream címe (`http://…/api/tracks/{id}/stream`).
    #[frb(sync)]
    pub fn load(&self, paths: Vec<String>, start: u32) {
        self.player.load(paths.iter().map(|p| Location::parse(p)), start as usize);
    }

    /// Számok a sor végére.
    #[frb(sync)]
    pub fn append(&self, paths: Vec<String>) {
        self.player.append(paths.iter().map(|p| Location::parse(p)));
    }

    /// A sor `after` utáni részének cseréje (a „Következik” szerkesztése); a szóló szám nem
    /// szakad meg.
    #[frb(sync)]
    pub fn set_upcoming(&self, after: u32, paths: Vec<String>) {
        self.player.set_upcoming(after as usize, paths.iter().map(|p| Location::parse(p)));
    }

    /// A szerverről játszott számok beállításai: a bejelentkezés tokenje (`Authorization:
    /// Bearer …`) és az ideiglenes letöltések mappája (alapból a rendszer ideiglenes mappája).
    /// A következő megnyitásoktól érvényes.
    #[frb(sync)]
    pub fn set_http_auth(&self, token: Option<String>, cache_dir: Option<String>) {
        let mut opts = HttpOptions::default();
        if let Some(t) = token.filter(|t| !t.is_empty()) {
            opts.headers.push(("Authorization".into(), format!("Bearer {t}")));
        }
        if let Some(dir) = cache_dir.filter(|d| !d.is_empty()) {
            opts.cache_dir = PathBuf::from(dir);
        }
        self.player.set_http(opts);
    }

    #[frb(sync)]
    pub fn play(&self) {
        self.player.play();
    }

    #[frb(sync)]
    pub fn pause(&self) {
        self.player.pause();
    }

    #[frb(sync)]
    pub fn toggle_pause(&self) {
        self.player.toggle_pause();
    }

    /// Ugrás a szóló számon belül (másodperc).
    #[frb(sync)]
    pub fn seek(&self, secs: f64) {
        self.player.seek(secs);
    }

    #[frb(sync)]
    pub fn seek_relative(&self, delta_secs: f64) {
        self.player.seek_relative(delta_secs);
    }

    #[frb(sync)]
    pub fn next(&self) {
        self.player.next();
    }

    /// Az előző szám; ha a jelenlegiben 3 mp-nél tovább jár, annak az elejére.
    #[frb(sync)]
    pub fn previous(&self) {
        self.player.previous();
    }

    /// Ugrás a sor `index`-edik számára.
    #[frb(sync)]
    pub fn jump(&self, index: u32) {
        self.player.jump(index as usize);
    }

    #[frb(sync)]
    pub fn stop(&self) {
        self.player.stop();
    }

    /// Tartási idő szünetben (ezredmásodperc; negatív: örökre, 0: azonnal elenged).
    #[frb(sync)]
    pub fn set_hold_ms(&self, hold_ms: i64) {
        self.player.set_hold(hold_policy(hold_ms));
    }

    #[frb(sync)]
    pub fn status(&self) -> PlayerStatus {
        let s = self.player.status();
        PlayerStatus { state: s.state.into(), index: s.index.map(|i| i as u32), position_secs: s.position_secs }
    }
}
