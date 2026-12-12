//! Dekódoló szál: parancsok, lejátszási sor, előre dekódolás az eszköz formátumában.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError};
use std::sync::Arc;
use std::time::Duration;

use super::{Cmd, Curve, Event, Shared, TrackInfo, Transition};
use crate::http::{HttpOptions, Remote};
use crate::input::Location;
use crate::output::crossfade;
use crate::output::feeder::{silence, Feeder};
use crate::output::{OpenFormat, OutputBackend, StreamSpec};
use crate::stretch::Stretch;
use crate::{AudioSource, Error, Result};

/// Egy adatcsomag hossza.
pub(super) const BLOCK: Duration = Duration::from_millis(50);

/// Az előző szám elejére ugrik az „előző” helyett, ha ennél tovább jár benne.
const RESTART_THRESHOLD_SECS: f64 = 3.0;

/// Ennél rövidebb Automix-átmenetnek nincs értelme: ilyenkor hézagmentes váltás jön.
const MIN_TRANSITION_SECS: f64 = 1.0;

/// A tempóillesztés legfeljebb ennyivel gyorsít vagy lassít (arány).
const MAX_TEMPO_BEND: f64 = 0.065;

/// A tempó az átmenet ennyiedrészéig közelít a bejövő száméhoz; onnan a bejövő szám a saját
/// tempójában, érintetlenül szól (a kimenő még halkul).
const TEMPO_RAMP: f64 = 0.75;

/// A dekódolótól a kimenetnek. Minden üzenet egy generációhoz tartozik; a kimenet a
/// régebbieket eldobja.
pub(super) enum Msg {
    /// A következő adat ebben a formátumban megy (ha eltér a megnyitottól: újranyitás).
    Format { epoch: u64, format: OpenFormat },
    /// Itt kezdődik egy szám, a `start_frame`-edik keretétől. `seek`: ugyanaz a szám szól
    /// tovább, csak máshonnan (tekerés). `mix`: Automix-átmenettel indul, az első ennyi
    /// keretében még az előző szám is szól.
    Track { epoch: u64, track: TrackInfo, start_frame: u64, seek: bool, mix: Option<u64> },
    /// Hang az eszköz formátumában (egész keretek).
    Data { epoch: u64, bytes: Vec<u8> },
    /// Véget ért az Automix-átmenet; a szóló szám itt tart (kimeneti keret).
    MixEnd { epoch: u64, frame: u64 },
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
            | Msg::MixEnd { epoch, .. }
            | Msg::End { epoch }
            | Msg::Stop { epoch } => *epoch,
        }
    }
}

/// A következő szám letöltése, előre elindítva (csak a szerver címeinél).
struct Prefetch {
    location: Location,
    result: Receiver<Result<Remote>>,
}

/// Folyamatban lévő Automix-átmenet: a kimenő szám, amely a bejövő (a `current`) alatt halkul.
struct Mixing {
    outgoing: Feeder,
    done: u64,
    total: u64,
    curve: Curve,
    tempo: Option<Tempo>,
}

/// Tempóillesztés az átmenet alatt: a közös tempó a kimenő szám tempójától a bejövőéig halad,
/// így az ütemek végig együtt maradnak. Mindkét szám hangmagasság-tartó nyújtáson megy át; a
/// bejövő a rámpa végén visszakapja a saját tempóját, és onnan érintetlenül folytatódik.
struct Tempo {
    from: f64,
    to: f64,
    out: Stretch,
    out_ready: Vec<f64>,
    /// `None`: a bejövő már a saját tempójában szól.
    inc: Option<Stretch>,
    inc_ready: Vec<f64>,
}

impl Tempo {
    /// A közös tempó az átmenet `t` (0…1) pontján.
    fn bpm(&self, t: f64) -> f64 {
        self.from + (self.to - self.from) * (t / TEMPO_RAMP).min(1.0)
    }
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
    transitions: Vec<Transition>,
    mixing: Option<Mixing>,
    /// Ennél a számnál (generáció, index) már eldőlt, lesz-e átmenet.
    mix_checked: Option<(u64, usize)>,
    /// Megnyitott, de átmenetre nem alkalmas következő szám: a hézagmentes váltás ezt használja.
    spare: Option<(Location, Box<dyn AudioSource>)>,
    /// A szóló szám már beolvasott, változatlan bájtjai, amelyek a forrás előtt mennek ki (a
    /// tempóillesztés után megmaradt bemenet).
    pushback: Vec<u8>,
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
        transitions: Vec::new(),
        mixing: None,
        mix_checked: None,
        spare: None,
        pushback: Vec::new(),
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
        if let Some(mut cmd) = cmd {
            if matches!(cmd, Cmd::Quit) {
                return;
            }
            // Egymás utáni tekerésekből (gyors kattintások, miközben a letöltés várat) csak az
            // utolsó számít: a többi fölösleges újranyitás és letöltés lenne.
            let mut after = None;
            while matches!(cmd, Cmd::Seek(_)) {
                match cmds.try_recv() {
                    Ok(Cmd::Seek(secs)) => cmd = Cmd::Seek(secs),
                    Ok(other) => {
                        after = Some(other);
                        break;
                    }
                    Err(_) => break,
                }
            }
            d.handle(cmd);
            if let Some(c) = after {
                if matches!(c, Cmd::Quit) {
                    return;
                }
                d.handle(c);
            }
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
            Cmd::Transitions(t) => self.transitions = t,
            Cmd::Load { items, start } => {
                // A dekódolás alatt álló szám csak akkor maradhat, ha az új sorban ugyanott
                // ugyanaz a fájl áll. Különben egy másik album azonos sorszámú száma helyett a
                // régi szólna újra az elejéről (a felületen már az új címével).
                if !matches!(&self.current, Some((i, _)) if *i == start && self.queue.get(*i) == items.get(start)) {
                    self.current = None;
                }
                self.queue = items;
                self.spare = None;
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
        self.mixing = None;
        self.pushback.clear();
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
                    self.outbox.push_back(Msg::Track { epoch: self.epoch, track, start_frame: start, seek, mix: None });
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
        if let Some((_, source)) = self.spare.take_if(|(l, _)| l == location) {
            return Ok(source);
        }
        if let Some(p) = self.prefetch.take_if(|p| &p.location == location) {
            return match p.result.recv() {
                Ok(r) => crate::source::open_remote(r?, &location.to_string(), &self.http),
                Err(_) => Err(Error::Network(format!("{location}: a letöltés leállt"))),
            };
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
            let _ = tx.send(crate::http::open(&url, &opts));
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

    /// Az `index`-edik szám utáni átmenet, ha a felület megadta, és a sor szerint is ez jön.
    fn transition_after(&self, index: usize) -> Option<Transition> {
        let (from, to) = (self.queue.get(index)?, self.queue.get(index + 1)?);
        self.transitions.iter().find(|t| &t.from == from && &t.to == to).cloned()
    }

    /// A következő szám megnyitása átmenethez. `None`, ha nem mehet a megnyitott kimeneten
    /// keverve (DSD, eltérő mintavétel vagy csatornaszám): ilyenkor hézagmentes váltás jön, és
    /// a megnyitott forrást az használja.
    fn open_mixable(&mut self, index: usize, fmt: &OpenFormat) -> Result<Option<Feeder>> {
        let mut source = self.open(index)?;
        let mut spec = StreamSpec::of(source.info());
        if spec.dop && self.backend.convert_dsd(&spec) {
            source = Box::new(crate::dsd2pcm::DsdToPcm::new(source)?);
            spec = StreamSpec::of(source.info());
        }
        if spec.dop || fmt.is_dsd() || !fmt.accepts(&spec) {
            self.spare = Some((self.queue[index].clone(), source));
            return Ok(None);
        }
        Feeder::for_output(source, fmt).map(Some)
    }

    /// Az átmenet indítása a kimenő szám `pos`-adik keretétől. `false`, ha nem lesz átmenet.
    fn begin_mix(&mut self, index: usize, t: &Transition, pos: u64) -> bool {
        let Some(fmt) = self.format else { return false };
        if !self.pushback.is_empty() {
            return false; // az előző átmenet maradéka még szól (nagyon rövid szám)
        }
        let next = index + 1;
        let mut incoming = match self.open_mixable(next, &fmt) {
            Ok(Some(f)) => f,
            Ok(None) => return false,
            Err(e) => {
                log::info!("{}: nincs átmenet ({e})", self.queue[next]);
                return false;
            }
        };
        let rate = f64::from(incoming.rate());
        let wanted = ((t.in_at.max(0.0) * rate).round() as u64).min(incoming.total_frames().unwrap_or(u64::MAX));
        let start = if wanted > 0 {
            match incoming.seek(wanted) {
                Ok(p) => p,
                Err(e) => {
                    log::info!("{}: nincs átmenet ({e})", self.queue[next]);
                    return false;
                }
            }
        } else {
            0
        };
        let (_, outgoing) = self.current.as_ref().expect("van szám");
        let mut total = (t.length.max(0.0) * rate).round() as u64;
        if let Some(n) = outgoing.total_frames() {
            total = total.min(n.saturating_sub(pos));
        }
        if let Some(n) = incoming.total_frames() {
            total = total.min(n.saturating_sub(start));
        }
        if (total as f64) < MIN_TRANSITION_SECS * rate {
            return false;
        }
        let (_, outgoing) = self.current.take().expect("van szám");
        let tempo = t.tempo.filter(|(a, b)| *a > 0.0 && *b > 0.0 && ((b / a) - 1.0).abs() <= MAX_TEMPO_BEND && a != b).map(|(from, to)| {
            let (r, ch) = (outgoing.rate(), outgoing.channels());
            Tempo { from, to, out: Stretch::new(r, ch, pos), out_ready: Vec::new(), inc: Some(Stretch::new(r, ch, start)), inc_ready: Vec::new() }
        });
        self.mixing = Some(Mixing { outgoing, done: 0, total, curve: t.curve, tempo });
        let track = TrackInfo { index: next, location: self.queue[next].clone(), info: incoming.source_info().clone() };
        self.current = Some((next, incoming));
        self.outbox.push_back(Msg::Track { epoch: self.epoch, track, start_frame: start, seek: false, mix: Some(total) });
        self.start_prefetch(next + 1);
        true
    }

    /// A szóló szám következő legfeljebb `frames` kerete változatlanul: előbb a visszatett
    /// bájtok, aztán a forrás. `Ok(0)`: vége a számnak.
    fn read_current(&mut self, frames: usize, out: &mut Vec<u8>) -> Result<usize> {
        let Some((_, feeder)) = self.current.as_mut() else { return Ok(0) };
        let bpf = feeder.bytes_per_frame();
        if !self.pushback.is_empty() {
            let n = (frames * bpf).min(self.pushback.len());
            out.extend(self.pushback.drain(..n));
            return Ok(n / bpf);
        }
        feeder.read(frames, out)
    }

    /// Egy adatcsomag az átmenetből: a bejövő szám, alatta a halkuló kimenő.
    fn produce_mix(&mut self) {
        let (Some((index, incoming)), Some(m), Some(fmt)) = (self.current.as_ref(), self.mixing.as_ref(), self.format) else {
            self.mixing = None;
            return;
        };
        let index = *index;
        let ch = usize::from(fmt.channels);
        let frames = (((BLOCK.as_secs_f64() * f64::from(incoming.rate())) as usize).max(256) as u64).min(m.total - m.done) as usize;
        let t = (m.done as f64 + frames as f64 / 2.0) / m.total as f64;
        let bytes = if m.tempo.is_some() { self.mix_block_tempo(frames, t, &fmt) } else { self.mix_block(frames, &fmt) };
        let bytes = match bytes {
            Ok(b) if !b.is_empty() => b,
            Ok(_) => {
                // A bejövő szám az átmenet közben véget ért (nagyon rövid szám).
                self.mixing = None;
                self.current = None;
                self.start_track(index + 1, StartAt::Beginning, false, false);
                return;
            }
            Err(e) => {
                self.mixing = None;
                self.track_error(index, &e.to_string());
                self.current = None;
                self.start_track(index + 1, StartAt::Beginning, false, false);
                return;
            }
        };
        let n = (bytes.len() / (ch * fmt.format.bytes_per_sample())) as u64;
        self.outbox.push_back(Msg::Data { epoch: self.epoch, bytes });
        let m = self.mixing.as_mut().expect("átmenet");
        m.done += n;
        if m.done >= m.total {
            let mut m = self.mixing.take().expect("átmenet");
            if let Some(tempo) = m.tempo.as_mut() {
                self.hand_over(tempo, &fmt);
                if !tempo.inc_ready.is_empty() {
                    // A nyújtásból még kint lévő pár keret (legfeljebb fél szelet).
                    let mut rest = Vec::new();
                    crossfade::from_samples(&tempo.inc_ready, &fmt.format, &mut rest);
                    self.outbox.push_back(Msg::Data { epoch: self.epoch, bytes: rest });
                }
            }
            let (_, feeder) = self.current.as_ref().expect("van szám");
            let frame = feeder.position() - (self.pushback.len() / feeder.bytes_per_frame()) as u64;
            self.outbox.push_back(Msg::MixEnd { epoch: self.epoch, frame });
        }
    }

    /// Egy csomag tempóillesztés nélkül: a bejövő eredeti bájtjai közé keverve a kimenő.
    fn mix_block(&mut self, frames: usize, fmt: &OpenFormat) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(frames * fmt.bytes_per_frame());
        let n = self.read_current(frames, &mut bytes)?;
        if n == 0 {
            return Ok(bytes);
        }
        let m = self.mixing.as_mut().expect("átmenet");
        let mut under = Vec::with_capacity(bytes.len());
        if let Err(e) = m.outgoing.fill(n, &mut under) {
            log::warn!("az átmenet kimenő száma: {e}");
            under.clear();
            silence(&fmt.format, fmt.carrier(), usize::from(fmt.channels), n, &mut under)?;
        }
        crossfade::mix(&mut bytes, &under, &fmt.format, usize::from(fmt.channels), m.done, m.total, m.curve);
        Ok(bytes)
    }

    /// Egy csomag tempóillesztéssel: mindkét szám a közös tempóra nyújtva, mintákon keverve.
    fn mix_block_tempo(&mut self, frames: usize, t: f64, fmt: &OpenFormat) -> Result<Vec<u8>> {
        let ch = usize::from(fmt.channels);
        let want = frames * ch;
        // A bejövő: a rámpa végéig nyújtva, utána (átadás után) az eredeti mintái.
        let ramp_done = t >= TEMPO_RAMP;
        let mut tempo = self.mixing.as_mut().and_then(|m| m.tempo.take()).expect("tempó");
        let result = (|| -> Result<Vec<u8>> {
            if ramp_done && tempo.inc.is_some() {
                self.hand_over(&mut tempo, fmt);
            }
            let bpm = tempo.bpm(t);
            if let Some(st) = tempo.inc.as_mut() {
                let speed = bpm / tempo.to;
                let current = &mut self.current;
                pull(st, &mut tempo.inc_ready, want, speed, |need, buf| {
                    let Some((_, f)) = current.as_mut() else { return Ok(0) };
                    let mut raw = Vec::new();
                    let n = f.read(need, &mut raw)?;
                    crossfade::to_samples(&raw, &fmt.format, buf);
                    Ok(n)
                })?;
            } else {
                while tempo.inc_ready.len() < want {
                    let mut raw = Vec::new();
                    let n = self.read_current((want - tempo.inc_ready.len()) / ch, &mut raw)?;
                    if n == 0 {
                        break;
                    }
                    crossfade::to_samples(&raw, &fmt.format, &mut tempo.inc_ready);
                }
            }
            let got = tempo.inc_ready.len().min(want);
            if got == 0 {
                return Ok(Vec::new());
            }
            let mut inc: Vec<f64> = tempo.inc_ready.drain(..got).collect();
            // A kimenő: végig nyújtva (a vége után csend).
            let speed = bpm / tempo.from;
            let m = self.mixing.as_mut().expect("átmenet");
            let outgoing = &mut m.outgoing;
            pull(&mut tempo.out, &mut tempo.out_ready, got, speed, |need, buf| {
                let mut raw = Vec::new();
                if let Err(e) = outgoing.fill(need, &mut raw) {
                    log::warn!("az átmenet kimenő száma: {e}");
                    raw.clear();
                    silence(&fmt.format, fmt.carrier(), ch, need, &mut raw)?;
                }
                crossfade::to_samples(&raw, &fmt.format, buf);
                Ok(need)
            })?;
            let out: Vec<f64> = tempo.out_ready.drain(..got.min(tempo.out_ready.len())).collect();
            crossfade::mix_samples(&mut inc, &out, ch, m.done, m.total, m.curve);
            let mut bytes = Vec::with_capacity(got * fmt.format.bytes_per_sample());
            crossfade::from_samples(&inc, &fmt.format, &mut bytes);
            Ok(bytes)
        })();
        if let Some(m) = self.mixing.as_mut() {
            m.tempo = Some(tempo);
        }
        result
    }

    /// A bejövő szám nyújtásának vége: a már beolvasott, fel nem használt bemenete pontosan
    /// visszaalakítva a forrás elé kerül, így onnan érintetlenül szól tovább.
    fn hand_over(&mut self, tempo: &mut Tempo, fmt: &OpenFormat) {
        let Some(st) = tempo.inc.take() else { return };
        let (_, rest) = st.finish();
        let mut raw = Vec::with_capacity(rest.len() * fmt.format.bytes_per_sample());
        crossfade::from_samples(&rest, &fmt.format, &mut raw);
        raw.append(&mut self.pushback);
        self.pushback = raw;
    }

    /// Egy adatcsomag a jelenlegi számból; a szám végén a következő előkészítése.
    fn produce(&mut self) {
        if self.mixing.is_some() {
            self.produce_mix();
            return;
        }
        let Some((index, feeder)) = self.current.as_ref() else { return };
        let (index, rate) = (*index, feeder.rate());
        let pos = feeder.position() - (self.pushback.len() / feeder.bytes_per_frame()) as u64;
        let mut frames = ((BLOCK.as_secs_f64() * f64::from(rate)) as usize).max(256);
        // Automix: az átmenet pontosan a megadott keretnél kezdődik.
        if self.mix_checked != Some((self.epoch, index))
            && let Some(t) = self.transition_after(index)
        {
            let out = (t.out_at.max(0.0) * f64::from(rate)).round() as u64;
            if pos >= out {
                self.mix_checked = Some((self.epoch, index));
                if self.begin_mix(index, &t, pos) {
                    return;
                }
            } else {
                frames = frames.min((out - pos) as usize);
            }
        }
        let mut bytes = Vec::with_capacity(frames * self.current.as_ref().map_or(0, |(_, f)| f.bytes_per_frame()));
        match self.read_current(frames, &mut bytes) {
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

/// Legalább `want` minta a nyújtásból a `ready` pufferbe. A `feed` legfeljebb a kért számú
/// keretet olvassa a pufferbe, és visszaadja, hányat; a forrás vége után csend jár.
fn pull(
    st: &mut Stretch,
    ready: &mut Vec<f64>,
    want: usize,
    speed: f64,
    mut feed: impl FnMut(usize, &mut Vec<f64>) -> Result<usize>,
) -> Result<()> {
    while ready.len() < want {
        let need = st.needs(speed);
        if need == 0 {
            ready.extend(st.step(speed).expect("van elég bemenet"));
            continue;
        }
        let mut buf = Vec::new();
        let got = feed(need, &mut buf)?;
        st.push(&buf);
        if got < need {
            // A forrás véget ért: a hiány csend (a csatornaszámot a nyújtás ismeri).
            st.pad(need - got);
        }
    }
    Ok(())
}
