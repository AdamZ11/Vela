//! Dekódoló szál: parancsok, lejátszási sor, előre dekódolás az eszköz formátumában.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError};
use std::sync::Arc;
use std::time::Duration;

use super::{Cmd, Event, Shared, TrackInfo};
use crate::http::{HttpBytes, HttpOptions};
use crate::input::{ByteSource, Location};
use crate::output::feeder::Feeder;
use crate::output::{OpenFormat, OutputBackend, StreamSpec};
use crate::{AudioSource, Error, Result};

/// Egy adatcsomag hossza.
pub(super) const BLOCK: Duration = Duration::from_millis(50);

/// Az előző szám elejére ugrik az „előző” helyett, ha ennél tovább jár benne.
const RESTART_THRESHOLD_SECS: f64 = 3.0;

/// A dekódolótól a kimenetnek. Minden üzenet egy generációhoz tartozik; a kimenet a
/// régebbieket eldobja.
pub(super) enum Msg {
    /// A következő adat ebben a formátumban megy (ha eltér a megnyitottól: újranyitás).
    Format { epoch: u64, format: OpenFormat },
    /// Itt kezdődik egy szám, a `start_frame`-edik keretétől. `seek`: ugyanaz a szám szól
    /// tovább, csak máshonnan (tekerés).
    Track { epoch: u64, track: TrackInfo, start_frame: u64, seek: bool },
    /// Hang az eszköz formátumában (egész keretek).
    Data { epoch: u64, bytes: Vec<u8> },
    /// Vége a sornak.
    End { epoch: u64 },
    /// Leállítás.
    Stop { epoch: u64 },
}

impl Msg {
    pub(super) fn epoch(&self) -> u64 {
        match self {
            Msg::Format { epoch, .. }
            | Msg::Track { epoch, .. }
            | Msg::Data { epoch, .. }
            | Msg::End { epoch }
            | Msg::Stop { epoch } => *epoch,
        }
    }
}

/// A következő szám letöltése, előre elindítva (csak a szerver címeinél).
struct Prefetch {
    location: Location,
    result: Receiver<Result<HttpBytes>>,
}

struct Decoder {
    data: SyncSender<Msg>,
    backend: Arc<dyn OutputBackend>,
    shared: Arc<Shared>,
    events: Sender<Event>,
    queue: Vec<Location>,
    http: HttpOptions,
    prefetch: Option<Prefetch>,
    /// Az éppen dekódolt szám.
    current: Option<(usize, Feeder)>,
    /// A kimenetnek legutóbb jelzett formátum.
    format: Option<OpenFormat>,
    negotiated: HashMap<StreamSpec, OpenFormat>,
    outbox: VecDeque<Msg>,
    epoch: u64,
    /// A sor végét jeleztük, újabb szám még nincs.
    ended: bool,
}

pub(super) fn run(
    cmds: Receiver<Cmd>,
    data: SyncSender<Msg>,
    backend: Arc<dyn OutputBackend>,
    shared: Arc<Shared>,
    events: Sender<Event>,
) {
    let mut d = Decoder {
        data,
        backend,
        shared,
        events,
        queue: Vec::new(),
        http: HttpOptions::default(),
        prefetch: None,
        current: None,
        format: None,
        negotiated: HashMap::new(),
        outbox: VecDeque::new(),
        epoch: 0,
        ended: false,
    };
    loop {
        // Ha van mit csinálni, csak belesünk a parancsokba; ha nincs, várunk rájuk.
        let busy = d.current.is_some() || !d.outbox.is_empty();
        let cmd = if busy {
            match cmds.try_recv() {
                Ok(c) => Some(c),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        } else {
            match cmds.recv_timeout(Duration::from_millis(100)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        if let Some(cmd) = cmd {
            if matches!(cmd, Cmd::Quit) {
                return;
            }
            d.handle(cmd);
            continue;
        }
        if d.shared.quit.load(Ordering::Acquire) {
            return;
        }
        if !d.flush_outbox() {
            // Tele a kimenet sora: várunk egy kicsit (közben jöhet parancs).
            match cmds.recv_timeout(Duration::from_millis(5)) {
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(c) => d.handle(c),
                Err(RecvTimeoutError::Timeout) => {}
            }
            continue;
        }
        d.produce();
    }
}

impl Decoder {
    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Http(options) => self.http = options,
            Cmd::Load { items, start } => {
                self.queue = items;
                // Új sor: akkor is új szám, ha az indexe egyezik a régivel.
                self.shared.index.store(usize::MAX, Ordering::Release);
                self.goto(start, 0.0);
            }
            Cmd::Append(items) => {
                let first_new = self.queue.len();
                self.queue.extend(items);
                if let Some((i, _)) = &self.current
                    && *i + 1 == first_new
                {
                    self.start_prefetch(first_new);
                }
                if self.ended && self.current.is_none() {
                    // A sor végén álltunk: folytatás az új számokkal, hézag nélkül ha lehet.
                    self.ended = false;
                    self.start_track(first_new, StartAt::Beginning, false, false);
                }
            }
            Cmd::SetUpcoming { after, items } => self.set_upcoming(after, items),
            Cmd::Jump(index) => self.goto(index, 0.0),
            Cmd::Next => {
                if let Some(i) = self.playing_index() {
                    self.goto(i + 1, 0.0);
                }
            }
            Cmd::Previous => {
                if let Some(i) = self.playing_index() {
                    if self.shared.position_secs() > RESTART_THRESHOLD_SECS || i == 0 {
                        self.goto(i, 0.0);
                    } else {
                        self.goto(i - 1, 0.0);
                    }
                }
            }
            Cmd::Seek(secs) => {
                if let Some(i) = self.playing_index() {
                    self.goto(i, secs);
                }
            }
            Cmd::Stop => {
                self.bump();
                self.current = None;
                self.ended = false;
                self.shared.index.store(usize::MAX, Ordering::Release);
                self.shared.pos_frames.store(0, Ordering::Release);
                self.outbox.push_back(Msg::Stop { epoch: self.epoch });
            }
            Cmd::Quit => {}
        }
    }

    /// A sor `after` utáni részének cseréje (lásd [`super::Player::set_upcoming`]).
    fn set_upcoming(&mut self, after: usize, items: Vec<Location>) {
        let old_len = self.queue.len();
        let keep = after.saturating_add(1).min(old_len);
        let old = self.queue.split_off(keep);
        self.queue.extend(items);
        // Az első index, ahol a sor megváltozott.
        let changed_from = keep + old.iter().zip(&self.queue[keep..]).take_while(|(a, b)| a == b).count();
        if changed_from >= old_len.max(self.queue.len()) {
            return; // nincs változás
        }
        let playing = self.playing_index();
        // Ameddig a dekódoló eljutott: eddig minden a kimenet felé tarthat.
        let reached = match &self.current {
            Some((i, _)) => Some(*i),
            None if self.ended => old_len.checked_sub(1),
            None => None,
        };
        match (playing, reached) {
            // A szóló szám cserélődött ki (vagy tűnt el): a helyén lévő indul, új számként.
            (Some(p), _) if p >= changed_from => {
                self.current = None;
                self.shared.index.store(usize::MAX, Ordering::Release);
                self.goto(p, 0.0);
            }
            // Egy már előre dekódolt szám változott: a szóló szám helyétől újra.
            (Some(p), Some(r)) if r >= changed_from => {
                let pos = self.shared.position_secs();
                self.goto(p, pos);
            }
            _ => {
                if let Some((i, _)) = &self.current {
                    let next = *i + 1;
                    self.start_prefetch(next);
                } else if self.ended && self.queue.len() > old_len.min(changed_from) {
                    // A sor végén álltunk: folytatás az új számokkal, hézag nélkül, ha lehet.
                    self.ended = false;
                    self.start_track(old_len.min(changed_from), StartAt::Beginning, false, false);
                }
            }
        }
    }

    /// A kimeneten szóló szám (ha még semmi nem szól, a dekódolt).
    fn playing_index(&self) -> Option<usize> {
        self.shared.index().or(self.current.as_ref().map(|(i, _)| *i))
    }

    /// Új generáció: minden eddig előre dekódolt adat érvénytelen.
    fn bump(&mut self) {
        self.epoch = self.shared.epoch.fetch_add(1, Ordering::AcqRel) + 1;
        self.outbox.clear();
        // A kimenet újra megkapja a formátumot (lehet, hogy a dekódoló már egy másik formátumú
        // számnál tartott, amit a kimenet még nem látott).
        self.format = None;
    }

    /// Ugrás a sor `index`-edik számának `secs` pozíciójára.
    fn goto(&mut self, index: usize, secs: f64) {
        self.bump();
        self.ended = false;
        if index >= self.queue.len() {
            self.current = None;
            self.finish_queue();
            return;
        }
        // Ha épp ezt a számot dekódoljuk, elég benne tekerni; különben újranyitjuk.
        if !matches!(&self.current, Some((i, _)) if *i == index) {
            self.current = None;
        }
        let seek = self.shared.index() == Some(index);
        self.start_track(index, StartAt::Secs(secs), true, seek);
    }

    /// Egy szám indítása. Ha `current` már ez a szám, abban teker. `user`: a felhasználó
    /// ugrott ide (a „most szóló” szám azonnal ez lesz); különben hézagmentes továbblépés,
    /// és a kimenet jelzi, amikor ténylegesen megszólal. `seek`: a kimeneten már ez a szám
    /// szól, csak máshonnan folytatódik.
    fn start_track(&mut self, mut index: usize, at: StartAt, user: bool, mut seek: bool) {
        let mut reuse = matches!(&self.current, Some((i, _)) if *i == index);
        while index < self.queue.len() {
            match self.prepare(index, reuse) {
                Ok(()) => {
                    let (_, feeder) = self.current.as_mut().expect("előkészítve");
                    let target = match at {
                        StartAt::Beginning => 0,
                        StartAt::Secs(s) => (s * f64::from(feeder.rate())).round() as u64,
                    };
                    let start = if target > 0 || reuse {
                        match feeder.seek(target) {
                            Ok(p) => p,
                            Err(e) => {
                                self.track_error(index, &e.to_string());
                                self.current = None;
                                index += 1;
                                reuse = false;
                                seek = false;
                                continue;
                            }
                        }
                    } else {
                        0
                    };
                    let (_, feeder) = self.current.as_ref().expect("előkészítve");
                    if user {
                        self.shared.index.store(index, Ordering::Release);
                        self.shared.rate.store(feeder.rate(), Ordering::Release);
                        self.shared.pos_frames.store(start, Ordering::Release);
                    }
                    let track = TrackInfo { index, location: self.queue[index].clone(), info: feeder.source_info().clone() };
                    self.outbox.push_back(Msg::Track { epoch: self.epoch, track, start_frame: start, seek });
                    return;
                }
                Err(e) => {
                    self.track_error(index, &e.to_string());
                    self.current = None;
                    index += 1;
                    reuse = false;
                    seek = false;
                }
            }
        }
        self.finish_queue();
    }

    /// A szám megnyitása, kimeneti formátum választása (lehetőleg a megnyitott marad).
    fn prepare(&mut self, index: usize, reuse: bool) -> Result<()> {
        if reuse && self.current.is_some() {
            let fmt = self.format_for_current()?;
            self.announce(fmt);
            return Ok(());
        }
        let mut source = self.open(index)?;
        let mut spec = StreamSpec::of(source.info());
        if spec.dop && self.backend.convert_dsd(&spec) {
            source = Box::new(crate::dsd2pcm::DsdToPcm::new(source)?);
            spec = StreamSpec::of(source.info());
        }
        let fmt = self.choose_format(&spec)?;
        let feeder = Feeder::for_output(source, &fmt)?;
        self.current = Some((index, feeder));
        self.announce(fmt);
        self.start_prefetch(index + 1);
        Ok(())
    }

    /// A szám megnyitása; ha a letöltése már elindult, azt használja.
    fn open(&mut self, index: usize) -> Result<Box<dyn AudioSource>> {
        let location = &self.queue[index];
        if let Some(p) = self.prefetch.take_if(|p| &p.location == location) {
            let bytes: Box<dyn ByteSource> = match p.result.recv() {
                Ok(r) => Box::new(r?),
                Err(_) => return Err(Error::Network(format!("{location}: a letöltés leállt"))),
            };
            return crate::source::open_bytes(bytes, location.extension().as_deref(), &location.to_string());
        }
        crate::source::open_location(location, &self.http)
    }

    /// A `index`-edik szám letöltésének indítása a háttérben (hézagmentes váltáshoz).
    fn start_prefetch(&mut self, index: usize) {
        let Some(location @ Location::Url(url)) = self.queue.get(index) else { return };
        if self.prefetch.as_ref().is_some_and(|p| &p.location == location) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (url, opts) = (url.clone(), self.http.clone());
        let spawned = std::thread::Builder::new().name("vela-elotoltes".into()).spawn(move || {
            let _ = tx.send(HttpBytes::open(&url, &opts));
        });
        self.prefetch = spawned.is_ok().then(|| Prefetch { location: location.clone(), result: rx });
    }

    fn format_for_current(&mut self) -> Result<OpenFormat> {
        let spec = self.current.as_ref().expect("van szám").1.spec();
        self.choose_format(&spec)
    }

    fn choose_format(&mut self, spec: &StreamSpec) -> Result<OpenFormat> {
        if let Some(f) = self.format
            && f.accepts(spec)
        {
            return Ok(f);
        }
        if let Some(f) = self.negotiated.get(spec) {
            return Ok(*f);
        }
        let f = self.backend.negotiate(spec)?;
        self.negotiated.insert(*spec, f);
        Ok(f)
    }

    fn announce(&mut self, fmt: OpenFormat) {
        if self.format != Some(fmt) {
            self.format = Some(fmt);
            self.outbox.push_back(Msg::Format { epoch: self.epoch, format: fmt });
        }
    }

    fn track_error(&self, index: usize, message: &str) {
        log::warn!("{}: {message}", self.queue[index]);
        let _ = self.events.send(Event::TrackError { index, location: self.queue[index].clone(), message: message.into() });
    }

    fn finish_queue(&mut self) {
        self.ended = true;
        self.current = None;
        self.outbox.push_back(Msg::End { epoch: self.epoch });
    }

    /// A várakozó üzenetek átadása a kimenetnek. `false`, ha a kimenet sora tele van.
    fn flush_outbox(&mut self) -> bool {
        while let Some(msg) = self.outbox.pop_front() {
            match self.data.try_send(msg) {
                Ok(()) => {}
                Err(TrySendError::Full(msg)) => {
                    self.outbox.push_front(msg);
                    return false;
                }
                Err(TrySendError::Disconnected(_)) => {
                    self.outbox.clear();
                    return true;
                }
            }
        }
        true
    }

    /// Egy adatcsomag a jelenlegi számból; a szám végén a következő előkészítése.
    fn produce(&mut self) {
        let Some((index, feeder)) = self.current.as_mut() else { return };
        let index = *index;
        let frames = ((BLOCK.as_secs_f64() * f64::from(feeder.rate())) as usize).max(256);
        let mut bytes = Vec::with_capacity(frames * feeder.bytes_per_frame());
        match feeder.read(frames, &mut bytes) {
            Ok(0) => {
                // Vége a számnak: a következő hézag nélkül folytatja, ha ugyanazon a
                // kimeneten mehet (ezt a prepare dönti el).
                self.current = None;
                self.start_track(index + 1, StartAt::Beginning, false, false);
            }
            Ok(_) => self.outbox.push_back(Msg::Data { epoch: self.epoch, bytes }),
            Err(e) => {
                // Dekódolási hiba a szám közepén: ami eddig megvolt, elmegy; jön a következő.
                if !bytes.is_empty() {
                    self.outbox.push_back(Msg::Data { epoch: self.epoch, bytes });
                }
                self.track_error(index, &e.to_string());
                self.current = None;
                self.start_track(index + 1, StartAt::Beginning, false, false);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum StartAt {
    Beginning,
    Secs(f64),
}
