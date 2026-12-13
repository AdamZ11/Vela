//! A lejátszó folyam a saját USB-meghajtón: a lejátszó egy gyűrűpufferbe ír, egy külön szál
//! izokron URB-kben küldi tovább a DAC-nak, és a DAC visszajelzése szerint méretezi a
//! csomagokat.

use std::os::fd::RawFd;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use super::desc::{AltSetting, Sync as EpSync};
use super::pace::{Pacer, Speed};
use super::usbfs::{self, Urb};
use super::{Session, SharedSession};
use crate::output::OutputStream;
use crate::output::ring::Ring;
use crate::{Error, Result};

/// Egyszerre ennyi adat-URB van a kernelnél.
const URBS: usize = 8;
/// Egy URB körülbelül ennyi ideig szól.
const URB_MS: u64 = 4;
/// A gyűrűpuffer hossza.
const RING_MS: u64 = 120;

struct Shared {
    ring: Ring,
    stop: AtomicBool,
    error: Mutex<Option<String>>,
    /// A kernelnél lévő (még nem szólt) keretek.
    inflight: AtomicUsize,
    underruns: AtomicU64,
    signal: (Mutex<()>, Condvar),
}

impl Shared {
    fn notify(&self) {
        let _g = self.signal.0.lock();
        self.signal.1.notify_all();
    }
}

pub struct UsbStream {
    session: SharedSession,
    fd: RawFd,
    alt: AltSetting,
    rate: u32,
    speed: Speed,
    frame_bytes: usize,
    buffer_frames: usize,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl UsbStream {
    pub(super) fn new(session: SharedSession, s: &Session, alt: AltSetting, rate: u32) -> Self {
        let frame_bytes = alt.frame_bytes();
        let buffer_frames = (u64::from(rate) * RING_MS / 1000) as usize;
        let shared = Arc::new(Shared {
            ring: Ring::new(buffer_frames * frame_bytes),
            stop: AtomicBool::new(false),
            error: Mutex::new(None),
            inflight: AtomicUsize::new(0),
            underruns: AtomicU64::new(0),
            signal: (Mutex::new(()), Condvar::new()),
        });
        Self { session, fd: s.fd, alt, rate, speed: s.speed, frame_bytes, buffer_frames, shared, thread: None }
    }

    fn check(&self) -> Result<()> {
        match self.shared.error.lock().ok().and_then(|e| e.clone()) {
            Some(e) => Err(Error::Output(e)),
            None => Ok(()),
        }
    }
}

impl OutputStream for UsbStream {
    fn buffer_frames(&self) -> usize {
        self.buffer_frames
    }

    fn wait(&mut self, timeout: Duration) -> Result<()> {
        self.check()?;
        if self.shared.ring.free() >= self.frame_bytes {
            return Ok(());
        }
        let (lock, cv) = &self.shared.signal;
        if let Ok(g) = lock.lock() {
            let _ = cv.wait_timeout(g, timeout);
        }
        self.check()
    }

    fn available(&mut self) -> Result<usize> {
        self.check()?;
        Ok(self.shared.ring.free() / self.frame_bytes)
    }

    fn padding(&mut self) -> Result<usize> {
        Ok(self.shared.ring.len() / self.frame_bytes + self.shared.inflight.load(Ordering::Relaxed))
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.check()?;
        let n = self.shared.ring.push(bytes);
        if n < bytes.len() {
            return Err(Error::Output("az USB-puffer megtelt".into()));
        }
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        if self.thread.is_some() {
            return Ok(());
        }
        self.shared.stop.store(false, Ordering::SeqCst);
        let shared = self.shared.clone();
        let (fd, alt, rate, speed, fb) = (self.fd, self.alt.clone(), self.rate, self.speed, self.frame_bytes);
        let handle = std::thread::Builder::new()
            .name("vela-usb".into())
            .spawn(move || {
                // Hangszál-prioritás (mint az Android THREAD_PRIORITY_URGENT_AUDIO); ha nem
                // engedi a rendszer, marad a normál.
                unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, -19) };
                if let Err(e) = run(fd, &alt, rate, speed, fb, &shared) {
                    log::warn!("USB-meghajtó: {e}");
                    if let Ok(mut slot) = shared.error.lock() {
                        slot.get_or_insert(e);
                    }
                }
                shared.notify();
            })
            .map_err(|e| Error::Output(e.to_string()))?;
        self.thread = Some(handle);
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.shared.inflight.store(0, Ordering::Relaxed);
        Ok(())
    }
}

impl Drop for UsbStream {
    fn drop(&mut self) {
        let _ = self.stop();
        let under = self.shared.underruns.load(Ordering::Relaxed);
        if under > 0 {
            log::info!("USB-meghajtó: {under} csomag csenddel pótolva (adathiány)");
        }
        // Nulla sávszélesség, majd a DAC vissza a rendszernek.
        let _ = usbfs::set_interface(self.fd, self.alt.interface, 0);
        super::close_session(&self.session);
    }
}

/// A szál: URB-k beküldése, begyűjtése, újratöltése, amíg le nem állítják.
fn run(fd: RawFd, alt: &AltSetting, rate: u32, speed: Speed, frame_bytes: usize, shared: &Shared) -> std::result::Result<(), String> {
    let ep = alt.endpoint;
    let mut pacer = Pacer::new(rate, speed, ep.interval, ep.max_packet, frame_bytes);
    let packets = ((pacer.packets_per_second() * URB_MS / 1000) as usize).max(1);
    let mut data: Vec<Urb> = (0..URBS).map(|_| Urb::new(ep.address, packets, ep.max_packet)).collect();
    let mut feedback = match (ep.sync, alt.feedback) {
        (EpSync::Async, Some(f)) => Some(Urb::new(f.address, 1, f.max_packet.max(4))),
        _ => None,
    };
    log::info!(
        "USB-meghajtó: {rate} Hz, {} bájt/keret, {:?}, {packets} csomag/URB, visszajelzés: {}",
        frame_bytes,
        speed,
        feedback.is_some()
    );

    let mut outstanding = 0usize;
    let mut fatal = None;
    for urb in data.iter_mut() {
        fill(urb, &mut pacer, frame_bytes, shared);
        match urb.submit(fd) {
            Ok(()) => outstanding += 1,
            Err(e) => {
                fatal = Some(describe(&e));
                break;
            }
        }
    }
    if fatal.is_none()
        && let Some(f) = feedback.as_mut()
    {
        f.packets_mut()[0].length = f.buf.len() as u32;
        match f.submit(fd) {
            Ok(()) => outstanding += 1,
            Err(e) => log::warn!("USB-meghajtó: visszajelzés nélkül megy tovább: {e}"),
        }
    }

    let mut reported = false;
    let mut rejected = false;
    while fatal.is_none() && !shared.stop.load(Ordering::SeqCst) {
        let done = match usbfs::reap(fd) {
            Ok(p) => p,
            Err(e) if e.raw_os_error() == Some(libc::EINTR) => continue,
            Err(e) => {
                fatal = Some(describe(&e));
                break;
            }
        };
        outstanding = outstanding.saturating_sub(1);
        if let Some(urb) = data.iter_mut().find(|u| u.ptr() == done) {
            shared.inflight.fetch_sub(urb.frames.min(shared.inflight.load(Ordering::Relaxed)), Ordering::Relaxed);
            let status = urb.header().status;
            if status == -libc::ENODEV || status == -libc::ESHUTDOWN {
                fatal = Some("Az USB DAC lecsatlakozott.".into());
                break;
            }
            fill(urb, &mut pacer, frame_bytes, shared);
            match urb.submit(fd) {
                Ok(()) => outstanding += 1,
                Err(e) => fatal = Some(describe(&e)),
            }
            shared.notify();
        } else if let Some(f) = feedback.as_mut().filter(|f| f.ptr() == done) {
            let p = f.packets()[0];
            if f.header().status == 0 && p.status == 0 && p.actual_length >= 3 {
                let n = p.actual_length as usize;
                let raw = &f.buf[..n.min(f.buf.len())];
                if pacer.feedback(raw) {
                    if let Some(r) = pacer.clock_ratio() {
                        super::set_measured_clock(r);
                    }
                    if !reported {
                        log::info!("USB-meghajtó: a DAC órája szerint {:.4} keret/csomag", pacer.frames_per_packet());
                        reported = true;
                    }
                } else if !rejected {
                    log::info!("USB-meghajtó: a visszajelzés ({raw:02x?}) messze a névlegestől, nem követi");
                    rejected = true;
                }
            }
            f.packets_mut()[0].length = f.buf.len() as u32;
            if f.submit(fd).is_ok() {
                outstanding += 1;
            }
        }
    }

    // Leállás: a kint lévő URB-ket visszavonja és begyűjti, mielőtt a memóriájuk felszabadul.
    for urb in data.iter().chain(feedback.iter()) {
        urb.discard(fd);
    }
    while outstanding > 0 {
        match usbfs::reap(fd) {
            Ok(_) => outstanding -= 1,
            Err(e) if e.raw_os_error() == Some(libc::EINTR) => {}
            Err(_) => break,
        }
    }
    match fatal {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Egy adat-URB feltöltése a gyűrűből; ha nincs elég adat, csenddel pótolja.
fn fill(urb: &mut Urb, pacer: &mut Pacer, frame_bytes: usize, shared: &Shared) {
    let mut offset = 0;
    let mut frames = 0;
    let max = urb.buf.len();
    let lengths: Vec<usize> = (0..urb.packets().len()).map(|_| pacer.next_packet()).collect();
    for (i, n) in lengths.into_iter().enumerate() {
        let bytes = (n * frame_bytes).min(max - offset);
        let got = shared.ring.pop(&mut urb.buf[offset..offset + bytes]);
        if got < bytes {
            urb.buf[offset + got..offset + bytes].fill(0);
            shared.underruns.fetch_add(1, Ordering::Relaxed);
        }
        urb.packets_mut()[i].length = bytes as u32;
        offset += bytes;
        frames += bytes / frame_bytes;
    }
    urb.frames = frames;
    shared.inflight.fetch_add(frames, Ordering::Relaxed);
}

fn describe(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(libc::ENODEV) | Some(libc::ESHUTDOWN) => "Az USB DAC lecsatlakozott.".into(),
        _ => format!("USB-átvitel: {e}"),
    }
}
