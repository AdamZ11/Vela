//! Kimeneti szál: a DAC etetése az előre dekódolt adatokból.
//!
//! Eseményvezérelt kizárólagos módban minden eseménynél egy teljes puffert kell írni; ha
//! nincs elég adat (tekerés után, lassú forrás), csenddel egészítjük ki. Formátumváltásnál, a
//! sor végén és leállításkor még két puffernyi csendet írunk, hogy az utolsó hang biztosan
//! lejátszódjon, mielőtt a kimenetet lezárjuk.

use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::decode::Msg;
use super::{Event, PlayState, PlayerConfig, Shared, TrackInfo};
use crate::bitperfect::{self, PathFacts, Verdict};
use crate::output::fade::{self, Direction};
use crate::output::feeder::{silence, stamp_dop_markers};
use crate::output::{DeviceInfo, OpenFormat, OutputBackend, OutputStream};

/// Ennyi csendes puffer a kimenet lezárása előtt (az utolsó hang kifut).
const DRAIN_BUFFERS: usize = 2;

struct Open {
    stream: Box<dyn OutputStream>,
    format: OpenFormat,
    device: DeviceInfo,
    preroll_left: usize,
    started: bool,
}

/// Mi történjen, ha a kimenet kiürült.
#[derive(Debug, Clone, Copy)]
enum After {
    Reopen(OpenFormat),
    Ended,
    Stopped,
}

struct Playing {
    track: TrackInfo,
    /// Pozíció a számban (kimeneti keret): eddig ment ki a kimenetre.
    frames: u64,
    rate: u32,
}

/// A mostani szám egy kiírt darabja: a kimeneten hol kezdődik (az eszköz megnyitása óta
/// kiírt keretekben), és a számban honnan, milyen hosszan.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mark {
    dev: u64,
    frames: u64,
    len: u64,
}

/// A hallható pozíció: a kimenet pufferében (és a keverőben, Bluetooth-on a fülhallgatóban)
/// még ott áll a kiírt hang egy része, ezért a kiírt keretek száma előrébb jár annál, ami
/// szól. Androidon ez akár fél másodperc is lehet: ennyivel sietett a dalszöveg.
#[derive(Debug, Default)]
struct Heard {
    /// Az eszköz megnyitása óta kiírt összes keret (a csend is).
    written: u64,
    marks: VecDeque<Mark>,
}

impl Heard {
    /// Legfeljebb ennyi darabot tart (pufferenként egyet; bőven elég a legnagyobb pufferhez).
    const MAX_MARKS: usize = 512;

    fn reset_track(&mut self) {
        self.marks.clear();
    }

    fn reset_device(&mut self) {
        self.written = 0;
        self.marks.clear();
    }

    /// Egy kiírás: `n` keret ment ki, ebből a mostani szám `len` kerete a `offset`-edik
    /// kerettől, a számban a `frames`-edik kerettől.
    fn wrote(&mut self, n: u64, offset: u64, frames: u64, len: u64) {
        if len > 0 {
            if self.marks.len() >= Self::MAX_MARKS {
                self.marks.pop_front();
            }
            self.marks.push_back(Mark { dev: self.written + offset, frames, len });
        }
        self.written += n;
    }

    /// A számban hol tart a hang, ha a kimenet `delay` keretnyivel jár a kiírás mögött.
    /// `None`, ha a mostani számból még semmi nem ment ki.
    fn position(&mut self, delay: u64) -> Option<u64> {
        let heard = self.written.saturating_sub(delay);
        while self.marks.len() > 1 && self.marks[1].dev <= heard {
            self.marks.pop_front();
        }
        let m = self.marks.front()?;
        Some(m.frames + heard.saturating_sub(m.dev).min(m.len))
    }
}

struct Render {
    data: Receiver<Msg>,
    backend: Arc<dyn OutputBackend>,
    shared: Arc<Shared>,
    events: Sender<Event>,
    config: PlayerConfig,
    out: Option<Open>,
    /// A legutóbb megnyitott formátum (szünet utáni újranyitáshoz).
    last_format: Option<OpenFormat>,
    pending: Option<Msg>,
    epoch: u64,
    buf: Vec<u8>,
    pos: usize,
    playing: Option<Playing>,
    /// DoP-jelölő állapota (a kimenet számolja, így számok és tekerés között sem törik meg).
    phase: usize,
    drain: Option<(After, usize)>,
    /// Nem jön több adat (sor vége vagy leállítás).
    idle: bool,
    /// Mióta nem szól semmi (szünet, sor vége): ehhez képest számít a tartási idő.
    quiet_since: Option<Instant>,
    last_report: Instant,
    scratch: Vec<u8>,
    /// Mikor kezdődött az új generáció (ugrás, tekerés): mérjük, mennyi idő múlva szól.
    epoch_started: Option<Instant>,
    /// Kézi átmenet előtti hang, lehalkítva; a következő adat előtt megy ki.
    tail: Vec<u8>,
    tail_pos: usize,
    /// Felhangosítás folyamatban: ennyi keret ment ki belőle eddig.
    fade_in: Option<usize>,
    /// A szünet kezdetén már lehalkítottunk.
    pause_faded: bool,
    /// Automix-átmenet tart (a dekódoló jelzi a végét).
    in_mix: bool,
    heard: Heard,
}

pub(super) fn run(
    data: Receiver<Msg>,
    backend: Arc<dyn OutputBackend>,
    shared: Arc<Shared>,
    events: Sender<Event>,
    config: PlayerConfig,
) {
    let mut r = Render {
        data,
        backend,
        shared,
        events,
        config,
        out: None,
        last_format: None,
        pending: None,
        epoch: 0,
        buf: Vec::new(),
        pos: 0,
        playing: None,
        phase: 0,
        drain: None,
        idle: true,
        quiet_since: None,
        last_report: Instant::now(),
        scratch: Vec::new(),
        epoch_started: None,
        tail: Vec::new(),
        tail_pos: 0,
        fade_in: None,
        pause_faded: false,
        in_mix: false,
        heard: Heard::default(),
    };
    while !r.shared.quit.load(Ordering::Acquire) {
        let alive = if r.out.is_some() { r.tick() } else { r.tick_closed() };
        if !alive {
            break;
        }
    }
    r.close();
}

impl Render {
    fn paused(&self) -> bool {
        self.shared.paused.load(Ordering::Acquire)
    }

    fn set_state(&self, s: PlayState) {
        self.shared.set_state(s, &self.events);
    }

    /// A kézi átmenet hossza keretben a megnyitott kimeneten (DSD-nél 0).
    fn fade_frames(&self) -> usize {
        match &self.out {
            Some(o) if !o.format.is_dsd() => o.format.frames_for(self.config.transition_fade),
            _ => 0,
        }
    }

    /// Legfeljebb `max` keret a még ki nem írt adatból, lehalkítva (a végén csend).
    fn take_faded(&mut self, max: usize) -> Vec<u8> {
        let Some(o) = &self.out else { return Vec::new() };
        let (fmt, ch, bpf) = (o.format.format, usize::from(o.format.channels), o.format.bytes_per_frame());
        let n = max.min((self.buf.len() - self.pos.min(self.buf.len())) / bpf);
        let mut bytes = self.buf[self.pos..self.pos + n * bpf].to_vec();
        self.pos += n * bpf;
        fade::apply(&mut bytes, &fmt, ch, 0, n, Direction::Down);
        bytes
    }

    /// Ha a dekódoló új generációt kezdett (tekerés, ugrás), a régi adat érvénytelen.
    fn sync_generation(&mut self) {
        let g = self.shared.epoch.load(Ordering::Acquire);
        if g != self.epoch {
            self.epoch = g;
            self.epoch_started = Some(Instant::now());
            // Kézi átmenet: a régi hang rövid lehalkítással ér véget, az új felhangosodik.
            let fade = self.fade_frames();
            if fade > 0 {
                if self.playing.is_some() && !self.paused() && self.tail_pos >= self.tail.len() {
                    self.tail = self.take_faded(fade);
                    self.tail_pos = 0;
                }
                self.fade_in = Some(0);
            }
            self.buf.clear();
            self.pos = 0;
            self.playing = None;
            self.drain = None;
            self.idle = false;
            if matches!(&self.pending, Some(m) if m.epoch() < g) {
                self.pending = None;
            }
        }
    }

    /// A következő érvényes üzenet, várakozás nélkül.
    fn next_msg(&mut self) -> Result<Option<Msg>, ()> {
        loop {
            let msg = match self.pending.take() {
                Some(m) => m,
                None => match self.data.try_recv() {
                    Ok(m) => m,
                    Err(TryRecvError::Empty) => return Ok(None),
                    Err(TryRecvError::Disconnected) => return Err(()),
                },
            };
            if msg.epoch() < self.shared.epoch.load(Ordering::Acquire) {
                continue;
            }
            if msg.epoch() > self.epoch {
                self.sync_generation();
            }
            return Ok(Some(msg));
        }
    }

    /// Nincs megnyitott kimenet: várunk, amíg kell.
    fn tick_closed(&mut self) -> bool {
        self.sync_generation();
        if self.paused() {
            if self.playing.is_some() {
                self.set_state(PlayState::Paused);
            }
            std::thread::sleep(Duration::from_millis(20));
            return true;
        }
        let msg = match self.pending.take() {
            Some(m) => Some(m),
            None => match self.data.recv_timeout(Duration::from_millis(20)) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return false,
            },
        };
        let Some(msg) = msg else {
            // Szünet utáni folytatás elengedett eszközzel: újranyitás a régi formátumban.
            if !self.idle
                && (self.playing.is_some() || self.pos < self.buf.len())
                && let Some(f) = self.last_format
            {
                self.open(f);
            }
            return true;
        };
        if msg.epoch() < self.shared.epoch.load(Ordering::Acquire) {
            return true;
        }
        if msg.epoch() > self.epoch {
            self.sync_generation();
        }
        match msg {
            Msg::Format { format, .. } => self.open(format),
            Msg::End { .. } => self.finish(After::Ended),
            Msg::Stop { .. } => self.finish(After::Stopped),
            m @ (Msg::Track { .. } | Msg::Data { .. } | Msg::MixEnd { .. }) => {
                self.pending = Some(m);
                match self.last_format {
                    Some(f) => self.open(f),
                    None => {
                        log::error!("adat érkezett formátum nélkül");
                        self.pending = None;
                    }
                }
            }
        }
        true
    }

    fn open(&mut self, format: OpenFormat) {
        self.close();
        // A régi formátumú, lehalkított maradék nem mehet ki az új formátumú kimenetre.
        self.tail.clear();
        self.tail_pos = 0;
        match self.backend.open(&format) {
            Ok((stream, device)) => {
                // DSD előtt rövid DSD-csend: a DAC addig átvált DSD-re, és nem vész el a szám eleje.
                let preroll = if format.is_dsd() && stream.realtime() { format.frames_for(self.config.dop_preroll) } else { 0 };
                let _ = self.events.send(Event::DeviceOpened { device: device.clone(), format });
                self.out = Some(Open { stream, format, device, preroll_left: preroll, started: false });
                self.heard.reset_device();
                self.last_format = Some(format);
            }
            Err(e) => self.output_failed(&e.to_string()),
        }
    }

    fn close(&mut self) {
        if let Some(mut o) = self.out.take() {
            let _ = o.stream.stop();
        }
    }

    fn output_failed(&mut self, message: &str) {
        log::error!("kimenet: {message}");
        self.close();
        self.shared.paused.store(true, Ordering::Release);
        self.set_state(PlayState::Paused);
        let _ = self.events.send(Event::OutputError(message.into()));
    }

    /// Egy puffernyi adat a megnyitott kimenetre.
    fn tick(&mut self) -> bool {
        self.sync_generation();
        let (realtime, started) = {
            let o = self.out.as_ref().expect("nyitva");
            (o.stream.realtime(), o.started)
        };
        if realtime && started {
            let o = self.out.as_mut().expect("nyitva");
            if let Err(e) = o.stream.wait(Duration::from_millis(200)) {
                self.output_failed(&e.to_string());
                return true;
            }
        }
        let avail = match self.out.as_mut().expect("nyitva").stream.available() {
            Ok(n) => n,
            Err(e) => {
                self.output_failed(&e.to_string());
                return true;
            }
        };
        let (format, bpf) = {
            let o = self.out.as_ref().expect("nyitva");
            (o.format, o.format.bytes_per_frame())
        };
        let channels = usize::from(format.channels);
        let mut out = std::mem::take(&mut self.scratch);
        out.clear();
        let mut real = 0usize;
        // A mostani szám hangja ebben a kiírásban innen kezdődik (keret a kiírásban, keret a számban).
        let mut cur = self.playing.as_ref().map(|p| (0usize, p.frames));
        let mut alive = true;

        let preroll = self.out.as_ref().map_or(0, |o| o.preroll_left);
        if preroll > 0 {
            let n = preroll.min(avail);
            let _ = silence(&format.format, format.carrier(), channels, n, &mut out);
            self.out.as_mut().expect("nyitva").preroll_left -= n;
        } else if let Some((_, left)) = &mut self.drain {
            if realtime {
                let _ = silence(&format.format, format.carrier(), channels, avail, &mut out);
            }
            *left = left.saturating_sub(1);
        } else if self.paused() || self.idle {
            if self.paused() && self.playing.is_some() {
                self.set_state(PlayState::Paused);
                if !self.pause_faded {
                    // Szünet: a hang rövid lehalkítással áll meg (ezek a keretek le is játszódnak).
                    self.pause_faded = true;
                    let fade = self.fade_frames().min(avail);
                    if fade > 0 {
                        let bytes = self.take_faded(fade);
                        let n = bytes.len() / bpf;
                        out.extend_from_slice(&bytes);
                        if let Some(p) = &mut self.playing {
                            p.frames += n as u64;
                        }
                    }
                }
            }
            if !self.paused() && self.idle {
                // A sor végén / leállítva: ha új szám jön (pl. hozzáadták a sorhoz), indul.
                match self.next_msg() {
                    Ok(Some(m)) => {
                        self.pending = Some(m);
                        self.idle = false;
                    }
                    Ok(None) => {}
                    Err(()) => alive = false,
                }
            }
            self.quiet_since.get_or_insert_with(Instant::now);
            if realtime {
                let missing = avail - out.len() / bpf;
                let _ = silence(&format.format, format.carrier(), channels, missing, &mut out);
            } else if out.is_empty() {
                std::thread::sleep(Duration::from_millis(2));
            }
        } else {
            if self.pause_faded {
                // Folytatás szünet után: felhangosítás.
                self.pause_faded = false;
                if self.fade_frames() > 0 {
                    self.fade_in = Some(0);
                }
            }
            // Lejátszás: adat a sorból, amíg a puffer meg nem telik. Elöl a kézi átmenet előtti,
            // lehalkított régi hang.
            let fade = self.fade_frames();
            while out.len() < avail * bpf {
                if self.tail_pos < self.tail.len() {
                    let n = (avail * bpf - out.len()).min(self.tail.len() - self.tail_pos);
                    out.extend_from_slice(&self.tail[self.tail_pos..self.tail_pos + n]);
                    self.tail_pos += n;
                    continue;
                }
                if self.pos < self.buf.len() {
                    let n = (avail * bpf - out.len()).min(self.buf.len() - self.pos);
                    let start = out.len();
                    out.extend_from_slice(&self.buf[self.pos..self.pos + n]);
                    if let Some(done) = self.fade_in {
                        fade::apply(&mut out[start..], &format.format, channels, done, fade, Direction::Up);
                        let done = done + n / bpf;
                        self.fade_in = if done >= fade { None } else { Some(done) };
                    }
                    self.pos += n;
                    real += n / bpf;
                    if let Some(p) = &mut self.playing {
                        p.frames += (n / bpf) as u64;
                    }
                    continue;
                }
                match self.next_msg() {
                    Err(()) => {
                        alive = false;
                        break;
                    }
                    Ok(None) => break,
                    Ok(Some(Msg::Data { bytes, .. })) => {
                        self.buf = bytes;
                        self.pos = 0;
                    }
                    Ok(Some(Msg::Track { track, start_frame, seek, mix, .. })) => {
                        self.track_started(track, start_frame, seek, mix, &format);
                        cur = Some((out.len() / bpf, start_frame));
                    }
                    Ok(Some(Msg::MixEnd { frame, .. })) => {
                        self.mix_ended(frame, &format);
                        cur = Some((out.len() / bpf, frame));
                    }
                    Ok(Some(Msg::Format { format: f, .. })) => {
                        if f != format {
                            self.drain = Some((After::Reopen(f), DRAIN_BUFFERS));
                            break;
                        }
                    }
                    Ok(Some(Msg::End { .. })) => {
                        self.drain = Some((After::Ended, DRAIN_BUFFERS));
                        break;
                    }
                    Ok(Some(Msg::Stop { .. })) => {
                        self.playing = None;
                        self.drain = Some((After::Stopped, DRAIN_BUFFERS));
                        break;
                    }
                }
            }
            if real > 0 {
                self.quiet_since = None;
                self.set_state(PlayState::Playing);
                if let Some(t) = self.epoch_started.take() {
                    log::info!("ugrás után {:.1} ms múlva szól", t.elapsed().as_secs_f64() * 1000.0);
                }
            }
            if out.len() < avail * bpf {
                if realtime {
                    // Adathiány (tekerés után, lassú forrás): csend, hogy a folyam ne akadjon meg.
                    let missing = avail - out.len() / bpf;
                    if self.epoch_started.is_none() && self.drain.is_none() {
                        // Lejátszás közben nem szabadna előfordulnia: ez hallható akadás.
                        let pos = self.playing.as_ref().map_or(0.0, |p| p.frames as f64 / f64::from(p.rate));
                        log::warn!(
                            "adathiány lejátszás közben: {missing} keret ({:.1} ms) a(z) {:.2} mp-nél",
                            missing as f64 * 1000.0 / f64::from(format.rate),
                            pos
                        );
                    }
                    let _ = silence(&format.format, format.carrier(), channels, missing, &mut out);
                } else if out.is_empty() && self.drain.is_none() {
                    // Teszt-kimenet: várunk az adatra.
                    match self.data.recv_timeout(Duration::from_millis(5)) {
                        Ok(m) => self.pending = Some(m),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => alive = false,
                    }
                }
            }
        }

        if format.dop {
            stamp_dop_markers(&format.format, channels, &mut out, &mut self.phase);
        }
        if !out.is_empty() || (realtime && avail > 0) {
            let o = self.out.as_mut().expect("nyitva");
            let res = o.stream.write(&out).and_then(|()| if o.started { Ok(()) } else { o.stream.start() });
            match res {
                Ok(()) => {
                    o.started = true;
                    let (offset, from) = cur.unwrap_or_default();
                    let len = self.playing.as_ref().map_or(0, |p| p.frames.saturating_sub(from));
                    self.heard.wrote((out.len() / bpf) as u64, offset as u64, from, len);
                }
                Err(e) => {
                    self.scratch = out;
                    self.output_failed(&e.to_string());
                    return alive;
                }
            }
        }
        self.scratch = out;

        // Kiürült a lánc: formátumváltás, sor vége vagy leállítás.
        if let Some((after, left)) = self.drain
            && (left == 0 || !realtime)
        {
            self.drain = None;
            self.finish(after);
        }
        self.report_position(false);
        self.check_hold();
        alive
    }

    fn track_started(&mut self, track: TrackInfo, start_frame: u64, seek: bool, mix: Option<u64>, format: &OpenFormat) {
        self.idle = false;
        let rate = format.rate;
        self.shared.index.store(track.index, Ordering::Release);
        self.shared.rate.store(rate, Ordering::Release);
        self.shared.pos_frames.store(start_frame, Ordering::Release);
        let was_mixing = std::mem::replace(&mut self.in_mix, mix.is_some());
        if let Some(len) = mix {
            let from = self.playing.as_ref().map(|p| p.track.index);
            let _ = self.events.send(Event::Transition { from, to: track.index, secs: len as f64 / f64::from(rate) });
        }
        let event = if seek {
            Event::Seeked { index: track.index, secs: start_frame as f64 / f64::from(rate) }
        } else {
            Event::TrackStarted { track: track.clone(), output: *format, verdict: path_verdict(&track, format, mix.is_some()) }
        };
        let _ = self.events.send(event);
        if seek && was_mixing {
            // Tekerés az átmenet közben: a kimenő szám eltűnt, a jelút újra a szóló számé.
            let _ = self.events.send(Event::PathChanged { index: track.index, verdict: path_verdict(&track, format, false) });
        }
        self.playing = Some(Playing { track, frames: start_frame, rate });
        self.heard.reset_track();
        if !self.paused() {
            self.set_state(PlayState::Playing);
        }
        self.report_position(true);
    }

    /// Véget ért az Automix-átmenet: a pozíció a bejövő szám valódi helye (a tempóillesztés
    /// miatt eltérhet a kiírt keretekétől), a jelút újra a szóló számé.
    fn mix_ended(&mut self, frame: u64, format: &OpenFormat) {
        let Some(p) = &mut self.playing else { return };
        p.frames = frame;
        self.heard.reset_track();
        if std::mem::take(&mut self.in_mix) {
            let _ = self.events.send(Event::PathChanged { index: p.track.index, verdict: path_verdict(&p.track, format, false) });
        }
        self.report_position(true);
    }

    fn finish(&mut self, after: After) {
        self.in_mix = false;
        match after {
            After::Reopen(f) => self.open(f),
            After::Ended => {
                self.idle = true;
                self.report_position(true);
                self.set_state(PlayState::Ended);
                self.quiet_since = Some(Instant::now());
            }
            After::Stopped => {
                self.idle = true;
                self.playing = None;
                self.set_state(PlayState::Stopped);
                self.quiet_since = Some(Instant::now());
            }
        }
    }

    /// A hallható pozíció a mostani számban (kimeneti keret).
    fn heard_frames(&mut self) -> Option<u64> {
        let p = self.playing.as_ref()?;
        let o = self.out.as_mut();
        // Teszt-kimeneten (nem valós idejű) a kiírt hang azonnal „szól”.
        let Some(o) = o.filter(|o| o.stream.realtime() && o.started) else { return Some(p.frames) };
        let delay = o.stream.delay().unwrap_or(0) as u64;
        Some(self.heard.position(delay).unwrap_or(p.frames).min(p.frames))
    }

    fn report_position(&mut self, force: bool) {
        let Some(frames) = self.heard_frames() else { return };
        let Some(p) = &self.playing else { return };
        self.shared.pos_frames.store(frames, Ordering::Release);
        if force || self.last_report.elapsed() >= self.config.position_interval {
            self.last_report = Instant::now();
            let _ = self.events.send(Event::Position { index: p.track.index, secs: frames as f64 / f64::from(p.rate) });
        }
    }

    /// Szünetben / a sor végén a beállított idő után elengedi az eszközt.
    fn check_hold(&mut self) {
        let Some(since) = self.quiet_since else { return };
        if self.drain.is_some() {
            return;
        }
        let hold = self.shared.hold_ms.load(Ordering::Acquire);
        if hold != u64::MAX && since.elapsed() >= Duration::from_millis(hold) {
            if let Some(o) = &self.out {
                log::info!("{} elengedve", o.device.name);
            }
            self.close();
            self.quiet_since = None;
            let _ = self.events.send(Event::DeviceReleased);
        }
    }
}

/// A szóló szám jelútjának értékelése a megnyitott kimeneten.
fn path_verdict(track: &TrackInfo, format: &OpenFormat, automix: bool) -> Verdict {
    bitperfect::evaluate(&PathFacts {
        source_kind: track.info.kind,
        source_rate: track.info.sample_rate,
        transport: format.transport(),
        exclusive: !format.shared,
        software_volume_unity: true,
        eq_active: false,
        replaygain_active: false,
        automix_transition: automix,
        downmix: format.downmix_from.map(|from| (from, format.channels)),
    })
}

#[cfg(test)]
mod heard_tests {
    use super::Heard;

    #[test]
    fn the_heard_position_lags_by_the_output_delay() {
        let mut h = Heard::default();
        assert_eq!(h.position(0), None, "még semmi nem ment ki a számból");
        // Három puffernyi hang, egyenként 100 keret, a szám 1000. keretétől.
        h.wrote(100, 0, 1000, 100);
        h.wrote(100, 0, 1100, 100);
        h.wrote(100, 0, 1200, 100);
        assert_eq!(h.position(250), Some(1050), "250 keret még a pufferben");
        assert_eq!(h.position(150), Some(1150));
        // Szünet: csend megy ki, a pozíció nem lép tovább, de a puffer kiürül.
        h.wrote(100, 0, 1300, 0);
        h.wrote(100, 0, 1300, 0);
        assert_eq!(h.position(250), Some(1250));
        assert_eq!(h.position(100), Some(1300), "a csend nem viszi tovább");
    }

    #[test]
    fn a_new_track_starts_where_its_first_frame_goes_out() {
        let mut h = Heard::default();
        h.wrote(100, 0, 5000, 100);
        // Új szám a kiírás közepén: 40 keret még a régiből, aztán 60 az újból.
        h.reset_track();
        h.wrote(100, 40, 0, 60);
        assert_eq!(h.position(100), Some(0), "a régi szám még szól: az új az elején áll");
        assert_eq!(h.position(30), Some(30));
        assert_eq!(h.position(0), Some(60));
    }
}
