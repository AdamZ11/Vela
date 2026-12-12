//! Lejátszó: lejátszási sor, lejátszás/szünet, tekerés, következő/előző, hézagmentes váltás.
//!
//! Két háttérszál dolgozik:
//!
//! - **dekódoló** ([`decode`]): a parancsokat kezeli, és a soron következő számokat az eszköz
//!   bájtformátumában előre dekódolja (alapból kb. 2 másodpercnyit). Ha a következő szám
//!   ugyanazon a megnyitott kimeneten mehet (azonos mintavétel, csatornaszám, PCM/DoP), az
//!   előző utolsó mintája után **hézag nélkül** folytatja; ha nem, formátumváltást jelez.
//! - **kimeneti** ([`render`]): a DAC-ot eteti. Csak másol, ezért egy lassú lemez vagy NAS
//!   sem akasztja meg. Formátumváltáskor kiüríti a láncot, és újranyitja a kimenetet.
//!
//! A tekerés, ugrás és leállítás egy **generációszámot (epoch)** léptet: a kimenet a régebbi
//! generációhoz tartozó, már előre dekódolt adatot eldobja, így a változás azonnali.
//!
//! Szünetkor a kimenet a beállítás szerint ([`HoldPolicy`]) még csendet küld (azonnali
//! folytatás, a DAC DSD/PCM módja nem vált), majd elengedi az eszközt.
//!
//! **Automix:** ha a felület két egymást követő számhoz átmenetet ad ([`Transition`]), a
//! dekódoló a kimenő szám megadott pontján elindítja a következőt, és az átmenet idejére a
//! kettőt összekeveri. Csak akkor, ha a következő szám ugyanazon a megnyitott PCM-kimeneten
//! mehet (azonos mintavétel és csatornaszám; DSD-nél, eltérő formátumnál nincs keverés, marad
//! a hézagmentes váltás). Az átmenet előtt és után a jel érintetlen; a jelút az átmenet idejére
//! „Automix · PCM”, utána újra bit-perfect ([`Event::Transition`], [`Event::PathChanged`]).

mod decode;
mod render;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::bitperfect::Verdict;
use crate::http::HttpOptions;
pub use crate::output::crossfade::Curve;
use crate::input::Location;
use crate::output::{DeviceInfo, OpenFormat, OutputBackend};
use crate::StreamInfo;

/// Meddig tartsa meg a lejátszó a DAC-ot szünetben vagy a sor végén.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldPolicy {
    /// Azonnal elengedi: más programok rögtön használhatják.
    ReleaseImmediately,
    /// Ennyi ideig csendet küld, utána elengedi.
    For(Duration),
    /// Amíg a lejátszó fut, megtartja.
    Forever,
}

impl Default for HoldPolicy {
    fn default() -> Self {
        HoldPolicy::For(Duration::from_secs(30))
    }
}

impl HoldPolicy {
    fn to_millis(self) -> u64 {
        match self {
            HoldPolicy::ReleaseImmediately => 0,
            HoldPolicy::For(d) => d.as_millis().min(u128::from(u64::MAX - 1)) as u64,
            HoldPolicy::Forever => u64::MAX,
        }
    }

    fn from_millis(ms: u64) -> Self {
        match ms {
            0 => HoldPolicy::ReleaseImmediately,
            u64::MAX => HoldPolicy::Forever,
            ms => HoldPolicy::For(Duration::from_millis(ms)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlayerConfig {
    pub hold: HoldPolicy,
    /// Ennyit dekódol előre.
    pub read_ahead: Duration,
    /// DoP-kimenet megnyitása után ennyi DSD csend, hogy a DAC biztosan DSD módba váltson.
    pub dop_preroll: Duration,
    /// Ilyen gyakran küld pozíció-eseményt.
    pub position_interval: Duration,
    /// Kézi átmeneteknél (tekerés, ugrás, szünet, leállítás) ennyi idő alatt halkít le és
    /// fel, hogy ne kattanjon. 0: nyers vágás. A folyamatos lejátszást nem érinti.
    pub transition_fade: Duration,
}

impl Default for PlayerConfig {
    fn default() -> Self {
        Self {
            hold: HoldPolicy::default(),
            read_ahead: Duration::from_secs(2),
            dop_preroll: Duration::from_millis(50),
            position_interval: Duration::from_millis(250),
            transition_fade: Duration::from_millis(10),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PlayState {
    /// Nincs mit játszani (még nincs betöltve, vagy leállítva).
    Stopped = 0,
    Playing = 1,
    Paused = 2,
    /// A sor végére ért.
    Ended = 3,
}

impl PlayState {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => PlayState::Playing,
            2 => PlayState::Paused,
            3 => PlayState::Ended,
            _ => PlayState::Stopped,
        }
    }
}

/// Automix-átmenet két egymást követő szám között. A pontokat a felület adja (a szerver az
/// elemzésből számolja: ütemre igazítva, az outro és az intro szerint).
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    /// A kimenő szám.
    pub from: Location,
    /// A bejövő szám (a sorban közvetlenül a kimenő után).
    pub to: Location,
    /// Az átmenet kezdete a kimenő számban (másodperc).
    pub out_at: f64,
    /// Ahonnan a bejövő szám indul (másodperc).
    pub in_at: f64,
    /// Az átmenet hossza (másodperc).
    pub length: f64,
    pub curve: Curve,
    /// Tempóillesztés: a kimenő és a bejövő szám tempója (BPM; a bejövőé szükség esetén
    /// felezve vagy duplázva, hogy a kettő közel legyen). Legfeljebb 6,5% eltérésnél él.
    pub tempo: Option<(f64, f64)>,
}

/// Egy szám a sorból.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackInfo {
    /// Helye a sorban.
    pub index: usize,
    pub location: Location,
    pub info: StreamInfo,
}

impl TrackInfo {
    pub fn duration_secs(&self) -> Option<f64> {
        self.info.duration_secs()
    }
}

/// A felületnek szóló események.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Elkezdődött egy szám (a DAC-on ekkor szólal meg).
    TrackStarted { track: TrackInfo, output: OpenFormat, verdict: Verdict },
    /// Ugrás a szóló számon belül (tekerés, vagy az „előző” a szám elejére): a szám, a
    /// kimenet és a jelút nem változott, csak a pozíció.
    Seeked { index: usize, secs: f64 },
    /// Lejátszási pozíció a számon belül.
    Position { index: usize, secs: f64 },
    /// Automix-átmenet kezdődött: a `from` szám a következő `secs` másodpercben elhalkul, a `to`
    /// szám már szól (a rá vonatkozó [`Event::TrackStarted`] közvetlenül utána jön).
    Transition { from: Option<usize>, to: usize, secs: f64 },
    /// Megváltozott a szóló szám jelútja (pl. véget ért az Automix-átmenet, újra bit-perfect).
    PathChanged { index: usize, verdict: Verdict },
    State(PlayState),
    /// Megnyitotta a kimenetet (új formátumban).
    DeviceOpened { device: DeviceInfo, format: OpenFormat },
    /// Elengedte a kimenetet (szünet / sor vége után a beállított idő elteltével).
    DeviceReleased,
    /// Egy számot nem tudott lejátszani; a következővel folytatja.
    TrackError { index: usize, location: Location, message: String },
    /// A kimenet hibája (pl. kihúzták a DAC-ot); a lejátszó szünetel.
    OutputError(String),
}

/// A lejátszó pillanatnyi állapota.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Status {
    pub state: PlayState,
    pub index: Option<usize>,
    pub position_secs: f64,
}

enum Cmd {
    Load { items: Vec<Location>, start: usize },
    Append(Vec<Location>),
    SetUpcoming { after: usize, items: Vec<Location> },
    Http(HttpOptions),
    Jump(usize),
    Next,
    Previous,
    Seek(f64),
    Stop,
    Transitions(Vec<Transition>),
    Quit,
}

/// A két szál közös állapota.
struct Shared {
    epoch: AtomicU64,
    paused: AtomicBool,
    quit: AtomicBool,
    hold_ms: AtomicU64,
    state: AtomicU8,
    /// A szóló szám indexe (`usize::MAX`: nincs).
    index: AtomicUsize,
    /// Pozíció a szóló számban, kimeneti keretben, és a kimenet mintavétele.
    pos_frames: AtomicU64,
    rate: AtomicU32,
}

impl Shared {
    fn index(&self) -> Option<usize> {
        match self.index.load(Ordering::Acquire) {
            usize::MAX => None,
            i => Some(i),
        }
    }

    fn position_secs(&self) -> f64 {
        let rate = self.rate.load(Ordering::Acquire);
        if rate == 0 { 0.0 } else { self.pos_frames.load(Ordering::Acquire) as f64 / f64::from(rate) }
    }

    fn set_state(&self, s: PlayState, events: &Sender<Event>) {
        if self.state.swap(s as u8, Ordering::AcqRel) != s as u8 {
            let _ = events.send(Event::State(s));
        }
    }
}

/// A lejátszó kezelője. Eldobáskor leállítja a szálakat és elengedi az eszközt.
pub struct Player {
    cmd: Sender<Cmd>,
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Player {
    /// Új lejátszó a megadott kimeneten. Az eseményeket a visszaadott csatornán küldi.
    pub fn new(backend: Arc<dyn OutputBackend>, config: PlayerConfig) -> (Self, Receiver<Event>) {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let block = decode::BLOCK;
        let capacity = ((config.read_ahead.as_secs_f64() / block.as_secs_f64()).ceil() as usize).max(2);
        let (data_tx, data_rx) = mpsc::sync_channel(capacity);
        let shared = Arc::new(Shared {
            epoch: AtomicU64::new(0),
            paused: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            hold_ms: AtomicU64::new(config.hold.to_millis()),
            state: AtomicU8::new(PlayState::Stopped as u8),
            index: AtomicUsize::new(usize::MAX),
            pos_frames: AtomicU64::new(0),
            rate: AtomicU32::new(0),
        });

        let decoder = {
            let shared = shared.clone();
            let backend = backend.clone();
            let events = event_tx.clone();
            std::thread::Builder::new()
                .name("vela-dekodolo".into())
                .spawn(move || decode::run(cmd_rx, data_tx, backend, shared, events))
                .expect("dekódoló szál")
        };
        let renderer = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("vela-kimenet".into())
                .spawn(move || render::run(data_rx, backend, shared, event_tx, config))
                .expect("kimeneti szál")
        };
        (Self { cmd: cmd_tx, shared, threads: vec![decoder, renderer] }, event_rx)
    }

    /// Új lejátszási sor (helyi fájlok vagy a szerver címei); a `start`-adik számtól kezdve
    /// azonnal játszik.
    pub fn load<L: Into<Location>>(&self, items: impl IntoIterator<Item = L>, start: usize) {
        self.shared.paused.store(false, Ordering::Release);
        self.send(Cmd::Load { items: items.into_iter().map(Into::into).collect(), start });
    }

    /// Számok a sor végére.
    pub fn append<L: Into<Location>>(&self, items: impl IntoIterator<Item = L>) {
        self.send(Cmd::Append(items.into_iter().map(Into::into).collect()));
    }

    /// A sor `after` utáni részének cseréje (a „Következik” szerkesztése: következőként,
    /// eltávolítás, átrendezés, keverés, ürítés). Az `after`-edik és a korábbi számok maradnak,
    /// az indexük nem változik. A szóló szám nem szakad meg; ha a változás olyan számot érint,
    /// amit a lejátszó már előre dekódolt, a szóló szám jelenlegi helyétől újra dekódol. Ha a
    /// szóló szám maga cserélődött ki, az új szám az elejéről indul a helyén.
    pub fn set_upcoming<L: Into<Location>>(&self, after: usize, items: impl IntoIterator<Item = L>) {
        self.send(Cmd::SetUpcoming { after, items: items.into_iter().map(Into::into).collect() });
    }

    /// A HTTP-n megnyitott számok beállításai (pl. a bejelentkezés tokenje). A következő
    /// megnyitásoktól érvényes.
    pub fn set_http(&self, options: HttpOptions) {
        self.send(Cmd::Http(options));
    }

    pub fn play(&self) {
        self.shared.paused.store(false, Ordering::Release);
    }

    pub fn pause(&self) {
        self.shared.paused.store(true, Ordering::Release);
    }

    pub fn toggle_pause(&self) {
        self.shared.paused.fetch_xor(true, Ordering::AcqRel);
    }

    /// Ugrás a szóló számon belül (másodperc).
    pub fn seek(&self, secs: f64) {
        self.send(Cmd::Seek(secs.max(0.0)));
    }

    /// Ugrás a jelenlegi pozícióhoz képest.
    pub fn seek_relative(&self, delta_secs: f64) {
        self.seek(self.shared.position_secs() + delta_secs);
    }

    pub fn next(&self) {
        self.send(Cmd::Next);
    }

    /// Az előző szám; ha a jelenlegiben már 3 másodpercnél tovább járunk, annak az elejére.
    pub fn previous(&self) {
        self.send(Cmd::Previous);
    }

    /// Ugrás a sor `index`-edik számára, és lejátszás.
    pub fn jump(&self, index: usize) {
        self.shared.paused.store(false, Ordering::Release);
        self.send(Cmd::Jump(index));
    }

    pub fn stop(&self) {
        self.send(Cmd::Stop);
    }

    /// Az Automix-átmenetek (az összes eddigit lecseréli; üres lista: nincs Automix). Egy már
    /// elkezdett átmenet végigmegy.
    pub fn set_transitions(&self, transitions: Vec<Transition>) {
        self.send(Cmd::Transitions(transitions));
    }

    pub fn set_hold(&self, hold: HoldPolicy) {
        self.shared.hold_ms.store(hold.to_millis(), Ordering::Release);
    }

    pub fn hold(&self) -> HoldPolicy {
        HoldPolicy::from_millis(self.shared.hold_ms.load(Ordering::Acquire))
    }

    pub fn status(&self) -> Status {
        Status {
            state: PlayState::from_u8(self.shared.state.load(Ordering::Acquire)),
            index: self.shared.index(),
            position_secs: self.shared.position_secs(),
        }
    }

    fn send(&self, cmd: Cmd) {
        let _ = self.cmd.send(cmd);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Release);
        let _ = self.cmd.send(Cmd::Quit);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests;
