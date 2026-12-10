//! Kimeneti szál: a DAC etetése az előre dekódolt adatokból.
//!
//! Eseményvezérelt kizárólagos módban minden eseménynél egy teljes puffert kell írni; ha
//! nincs elég adat (tekerés után, lassú forrás), csenddel egészítjük ki. Formátumváltásnál, a
//! sor végén és leállításkor még két puffernyi csendet írunk, hogy az utolsó hang biztosan
//! lejátszódjon, mielőtt a kimenetet lezárjuk.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::decode::Msg;
use super::{Event, PlayState, PlayerConfig, Shared, TrackInfo};
use crate::bitperfect::{self, PathFacts};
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
    /// Pozíció a számban (kimeneti keret).
    frames: u64,
    rate: u32,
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

    /// Ha a dekódoló új generációt kezdett (tekerés, ugrás), a régi adat érvénytelen.
    fn sync_generation(&mut self) {
        let g = self.shared.epoch.load(Ordering::Acquire);
        if g != self.epoch {
            self.epoch = g;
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
            m @ (Msg::Track { .. } | Msg::Data { .. }) => {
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
        match self.backend.open(&format) {
            Ok((stream, device)) => {
                let preroll = if format.dop && stream.realtime() { format.frames_for(self.config.dop_preroll) } else { 0 };
                let _ = self.events.send(Event::DeviceOpened { device: device.clone(), format });
                self.out = Some(Open { stream, format, device, preroll_left: preroll, started: false });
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
        let mut alive = true;

        let preroll = self.out.as_ref().map_or(0, |o| o.preroll_left);
        if preroll > 0 {
            let n = preroll.min(avail);
            let _ = silence(&format.format, format.dop, channels, n, &mut out);
            self.out.as_mut().expect("nyitva").preroll_left -= n;
        } else if let Some((_, left)) = &mut self.drain {
            if realtime {
                let _ = silence(&format.format, format.dop, channels, avail, &mut out);
            }
            *left = left.saturating_sub(1);
        } else if self.paused() || self.idle {
            if self.paused() && self.playing.is_some() {
                self.set_state(PlayState::Paused);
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
                let _ = silence(&format.format, format.dop, channels, avail, &mut out);
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        } else {
            // Lejátszás: adat a sorból, amíg a puffer meg nem telik.
            while out.len() < avail * bpf {
                if self.pos < self.buf.len() {
                    let n = (avail * bpf - out.len()).min(self.buf.len() - self.pos);
                    out.extend_from_slice(&self.buf[self.pos..self.pos + n]);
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
                    Ok(Some(Msg::Track { track, start_frame, .. })) => self.track_started(track, start_frame, &format),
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
            }
            if out.len() < avail * bpf {
                if realtime {
                    // Adathiány (tekerés után, lassú forrás): csend, hogy a folyam ne akadjon meg.
                    let missing = avail - out.len() / bpf;
                    let _ = silence(&format.format, format.dop, channels, missing, &mut out);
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
                Ok(()) => o.started = true,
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

    fn track_started(&mut self, track: TrackInfo, start_frame: u64, format: &OpenFormat) {
        self.idle = false;
        let rate = format.rate;
        self.shared.index.store(track.index, Ordering::Release);
        self.shared.rate.store(rate, Ordering::Release);
        self.shared.pos_frames.store(start_frame, Ordering::Release);
        let verdict = bitperfect::evaluate(&PathFacts {
            source_kind: track.info.kind,
            source_rate: track.info.sample_rate,
            transport: format.transport(),
            exclusive: true,
            software_volume_unity: true,
            eq_active: false,
            replaygain_active: false,
            automix_transition: false,
        });
        let _ = self.events.send(Event::TrackStarted { track: track.clone(), output: *format, verdict });
        self.playing = Some(Playing { track, frames: start_frame, rate });
        if !self.paused() {
            self.set_state(PlayState::Playing);
        }
        self.report_position(true);
    }

    fn finish(&mut self, after: After) {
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

    fn report_position(&mut self, force: bool) {
        let Some(p) = &self.playing else { return };
        self.shared.pos_frames.store(p.frames, Ordering::Release);
        if force || self.last_report.elapsed() >= self.config.position_interval {
            self.last_report = Instant::now();
            let _ = self.events.send(Event::Position { index: p.track.index, secs: p.frames as f64 / f64::from(p.rate) });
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
