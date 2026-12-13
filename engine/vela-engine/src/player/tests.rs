//! A lejátszó tesztjei memóriába író kimeneten: mindegyik pontosan ellenőrzi, milyen bájtok
//! mentek volna a DAC-ra.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::dsd::testfiles;
use crate::output::feeder::tests::{noise, temp_file, wav, wav_multi};
use crate::output::memory::{MemoryBackend, Recorded};
use crate::pack::{self, DeviceFormat};

const TIMEOUT: Duration = Duration::from_secs(20);
/// A memória-kimenet a javasolt formátumot kapja: 24 bit 32 bites tárolóban.
const F32: DeviceFormat = DeviceFormat::new(32, 24);

struct Harness {
    mem: MemoryBackend,
    player: Player,
    events: Receiver<Event>,
    seen: Vec<Event>,
}

impl Harness {
    fn new(pace: Option<f64>, hold: HoldPolicy) -> Self {
        Self::with_fade(pace, hold, Duration::ZERO)
    }

    fn with_fade(pace: Option<f64>, hold: HoldPolicy, fade: Duration) -> Self {
        let mut mem = MemoryBackend::new();
        mem.pace = pace;
        let config = PlayerConfig {
            hold,
            position_interval: Duration::from_millis(10),
            transition_fade: fade,
            ..Default::default()
        };
        let (player, events) = Player::new(Arc::new(mem.clone()), config);
        Self { mem, player, events, seen: Vec::new() }
    }

    /// Események gyűjtése, amíg a feltétel nem teljesül.
    fn wait(&mut self, what: &str, pred: impl Fn(&Event) -> bool) {
        let end = Instant::now() + TIMEOUT;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(e) => {
                    let hit = pred(&e);
                    self.seen.push(e);
                    if hit {
                        return;
                    }
                }
                Err(_) => panic!("nem jött meg: {what}; eddigi események: {:#?}", self.seen),
            }
        }
    }

    fn wait_state(&mut self, s: PlayState) {
        self.wait(&format!("{s:?}"), |e| *e == Event::State(s));
    }

    fn wait_track(&mut self, index: usize) {
        self.wait(&format!("{index}. szám"), |e| matches!(e, Event::TrackStarted { track, .. } if track.index == index));
    }

    fn seeks(&self) -> Vec<(usize, f64)> {
        self.seen
            .iter()
            .filter_map(|e| if let Event::Seeked { index, secs } = e { Some((*index, *secs)) } else { None })
            .collect()
    }

    fn started(&self) -> Vec<usize> {
        self.seen
            .iter()
            .filter_map(|e| if let Event::TrackStarted { track, .. } = e { Some(track.index) } else { None })
            .collect()
    }

    /// A kimenet megnyitásonként: (formátum, kiírt bájtok).
    fn segments(&self) -> Vec<(crate::output::OpenFormat, Vec<u8>)> {
        let mut out: Vec<(crate::output::OpenFormat, Vec<u8>)> = Vec::new();
        for r in self.mem.log() {
            match r {
                Recorded::Opened(f) => out.push((f, Vec::new())),
                Recorded::Data(d) => out.last_mut().expect("megnyitás előtt nincs adat").1.extend_from_slice(&d),
                Recorded::Closed => {}
            }
        }
        out
    }
}

fn wav_file(name: &str, rate: u32, bits: u16, samples: &[i32]) -> PathBuf {
    temp_file(&format!("player-{name}.wav"), &wav(rate, bits, samples))
}

fn packed(parts: &[(&[i32], u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (samples, bits) in parts {
        pack::pack(samples, *bits, F32, &mut out).unwrap();
    }
    out
}

#[test]
fn same_format_tracks_are_gapless_and_bit_exact() {
    // 16 és 24 bites számok, páratlan hosszakkal: mind ugyanazon a megnyitott kimeneten.
    let a = noise(2 * 1001, 16, 1);
    let b = noise(2 * 777, 16, 2);
    let c = noise(2 * 5003, 24, 3);
    let files = vec![
        wav_file("g-a", 44_100, 16, &a),
        wav_file("g-b", 44_100, 16, &b),
        wav_file("g-c", 44_100, 24, &c),
    ];
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.load(files, 0);
    h.wait_state(PlayState::Ended);

    assert_eq!(h.started(), [0, 1, 2]);
    assert_eq!(h.mem.opens().len(), 1, "nincs újranyitás");
    assert_eq!(h.mem.bytes(), packed(&[(&a, 16), (&b, 16), (&c, 24)]), "hézag és veszteség nélkül");
}

#[test]
fn format_change_reopens_output() {
    let a = noise(2 * 3000, 16, 4);
    let b = noise(2 * 2000, 24, 5);
    let c = noise(2 * 1500, 24, 6);
    let files = vec![
        wav_file("f-a", 44_100, 16, &a),
        wav_file("f-b", 96_000, 24, &b),
        wav_file("f-c", 96_000, 24, &c),
    ];
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.load(files, 0);
    h.wait_state(PlayState::Ended);

    let seg = h.segments();
    assert_eq!(seg.len(), 2);
    assert_eq!(seg[0].0.rate, 44_100);
    assert_eq!(seg[0].1, packed(&[(&a, 16)]));
    assert_eq!(seg[1].0.rate, 96_000);
    assert_eq!(seg[1].1, packed(&[(&b, 24), (&c, 24)]), "a két 96 kHz-es szám hézag nélkül");
}

#[test]
fn dsd_then_pcm_keeps_dop_markers_continuous() {
    let left: Vec<u8> = (0..4096u32 * 2 + 100).map(|i| (i * 7) as u8).collect();
    let right: Vec<u8> = (0..4096u32 * 2 + 100).map(|i| (i * 13 + 1) as u8).collect();
    let dsd = temp_file("player-d.dsf", &testfiles::dsf(2_822_400, &[left.clone(), right.clone()], 4096));
    let pcm = noise(2 * 999, 16, 7);
    let files = vec![dsd, wav_file("d-b", 176_400, 16, &pcm)];
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.load(files, 0);
    h.wait_state(PlayState::Ended);

    let seg = h.segments();
    assert_eq!(seg.len(), 2, "DoP után PCM: újranyitás");
    assert!(seg[0].0.dop && !seg[1].0.dop);
    let (frames, rest) = seg[0].1.as_chunks::<8>();
    assert!(rest.is_empty());
    assert_eq!(frames.len(), left.len() / 2);
    for (i, f) in frames.iter().enumerate() {
        let m = if i % 2 == 0 { 0x05 } else { 0xFA };
        assert_eq!(f, &[0, left[2 * i + 1], left[2 * i], m, 0, right[2 * i + 1], right[2 * i], m], "{i}. keret");
    }
    assert_eq!(seg[1].1, packed(&[(&pcm, 16)]));
}

#[test]
fn native_dsd_is_bit_exact_and_reopens_only_on_format_change() {
    let bytes = |n: u32, k: u32| -> Vec<u8> { (0..n).map(|i| (i * k + i / 300) as u8).collect() };
    let (l1, r1) = (bytes(4096 * 2 + 100, 7), bytes(4096 * 2 + 100, 13));
    let (l2, r2) = (bytes(5000, 3), bytes(5000, 11));
    let (l3, r3) = (bytes(6001, 5), bytes(6001, 17));
    let pcm = noise(2 * 999, 16, 12);
    let files = vec![
        temp_file("player-n1.dsf", &testfiles::dsf(2_822_400, &[l1.clone(), r1.clone()], 4096)),
        temp_file("player-n2.dff", &testfiles::dff(2_822_400, &[l2.clone(), r2.clone()])),
        temp_file("player-n3.dsf", &testfiles::dsf(5_644_800, &[l3.clone(), r3.clone()], 4096)),
        wav_file("n-p", 44_100, 16, &pcm),
    ];
    let mut mem = MemoryBackend::new();
    mem.native_dsd = true;
    let config = PlayerConfig { position_interval: Duration::from_millis(10), ..Default::default() };
    let (player, events) = Player::new(Arc::new(mem.clone()), config);
    let mut h = Harness { mem, player, events, seen: Vec::new() };
    h.player.load(files, 0);
    h.wait_state(PlayState::Ended);

    let interleave = |l: &[u8], r: &[u8]| -> Vec<u8> { l.iter().zip(r).flat_map(|(a, b)| [*a, *b]).collect() };
    let seg = h.segments();
    let formats: Vec<_> = seg.iter().map(|(f, _)| (f.native_dsd, f.dsd_rate())).collect();
    assert_eq!(
        formats,
        [(true, Some(2_822_400)), (true, Some(5_644_800)), (false, None)],
        "két azonos rátájú DSD szám egy megnyitáson; DSD128-ra és PCM-re újranyitás"
    );
    let mut first = interleave(&l1, &r1);
    first.extend(interleave(&l2, &r2));
    assert_eq!(seg[0].1, first, "DSD64: bájtra pontosan, hézag nélkül");
    assert_eq!(seg[1].1, interleave(&l3, &r3), "DSD128");
    assert_eq!(seg[2].1, packed(&[(&pcm, 16)]));
    assert_eq!(h.started(), [0, 1, 2, 3]);
}

#[test]
fn seek_jumps_exactly_and_discards_read_ahead() {
    let rate = 48_000;
    let s = noise(2 * 4 * rate, 24, 8);
    let file = wav_file("s", rate as u32, 24, &s);
    let mut h = Harness::new(Some(10.0), HoldPolicy::default());
    h.player.load(vec![file], 0);
    h.wait_track(0);
    h.player.seek(2.0);
    h.wait_state(PlayState::Ended);

    let got = pack::unpack(&h.mem.bytes(), 24, F32);
    let tail = &s[2 * 2 * rate..];
    assert!(got.len() >= tail.len());
    assert_eq!(h.started(), [0], "a tekerés nem új szám");
    assert_eq!(h.seeks(), [(0, 2.0)]);
    let k = got.len() - tail.len();
    assert!(k < 2 * 2 * rate, "a tekerés előtt kevesebb ment ki, mint 2 mp");
    assert_eq!(&got[..k], &s[..k], "tekerés előtt: az eleje");
    assert_eq!(&got[k..], tail, "tekerés után: pontosan a 2. másodperctől");
    // a tekerés utáni első pozíció 2,0 mp
    let after: Vec<f64> = h
        .seen
        .iter()
        .filter_map(|e| if let Event::Position { secs, .. } = e { Some(*secs) } else { None })
        .collect();
    assert!(after.iter().any(|&p| (p - 2.0).abs() < 1e-9), "{after:?}");
}

#[test]
fn rapid_seeks_end_at_the_last_one() {
    let rate = 48_000;
    let s = noise(2 * 5 * rate, 24, 9);
    let file = wav_file("gyors", rate as u32, 24, &s);
    let mut h = Harness::new(Some(10.0), HoldPolicy::default());
    h.player.load(vec![file], 0);
    h.wait_track(0);
    // Gyors egymásutánban: a sorban álló tekerésekből csak az utolsó számít.
    h.player.seek(1.0);
    h.player.seek(2.0);
    h.player.seek(3.0);
    h.wait_state(PlayState::Ended);
    let got = pack::unpack(&h.mem.bytes(), 24, F32);
    let tail = &s[2 * 3 * rate..];
    assert_eq!(h.seeks().last(), Some(&(0, 3.0)));
    assert!(h.seeks().len() <= 3);
    assert_eq!(&got[got.len() - tail.len()..], tail, "a végén a 3. másodperctől szól");
}

#[test]
fn loading_another_queue_plays_the_new_track_at_the_same_index() {
    let rate = 48_000;
    let a = noise(2 * 3 * rate, 16, 21);
    let b = noise(2 * rate / 2, 16, 22);
    let mut h = Harness::new(Some(5.0), HoldPolicy::default());
    h.player.load(vec![wav_file("uj-sor-a", rate as u32, 16, &a)], 0);
    h.wait_track(0);
    // Másik album első száma (ugyanaz a sorszám, más fájl): ennek kell szólnia.
    h.player.load(vec![wav_file("uj-sor-b", rate as u32, 16, &b)], 0);
    h.wait_state(PlayState::Ended);
    let got = pack::unpack(&h.mem.bytes(), 16, F32);
    assert!(got.len() >= b.len());
    assert_eq!(&got[got.len() - b.len()..], &b[..], "a végén az új sor száma szól, nem a régi");
    assert_eq!(h.started().last(), Some(&0));
}

#[test]
fn next_skips_to_following_track() {
    let rate = 48_000;
    let a = noise(2 * 2 * rate, 16, 9);
    let b = noise(2 * rate / 2, 16, 10);
    let c = noise(2 * rate / 3, 16, 11);
    let files = vec![
        wav_file("n-a", rate as u32, 16, &a),
        wav_file("n-b", rate as u32, 16, &b),
        wav_file("n-c", rate as u32, 16, &c),
    ];
    let mut h = Harness::new(Some(5.0), HoldPolicy::default());
    h.player.load(files, 0);
    h.wait_track(0);
    h.player.next();
    h.wait_state(PlayState::Ended);

    assert_eq!(h.started(), [0, 1, 2]);
    let got = pack::unpack(&h.mem.bytes(), 16, F32);
    let k = got.len() - b.len() - c.len();
    assert!(k < a.len());
    assert_eq!(&got[..k], &a[..k]);
    assert_eq!(&got[k..k + b.len()], &b[..]);
    assert_eq!(&got[k + b.len()..], &c[..]);
}

#[test]
fn previous_restarts_current_track_after_three_seconds() {
    let rate = 8_000;
    let a = noise(2 * 6 * rate, 16, 12);
    let file = wav_file("p", rate as u32, 16, &a);
    let mut h = Harness::new(Some(10.0), HoldPolicy::default());
    h.player.load(vec![file], 0);
    h.wait("3,5 mp", |e| matches!(e, Event::Position { secs, .. } if *secs > 3.5));
    h.player.previous();
    h.wait_state(PlayState::Ended);
    assert_eq!(h.started(), [0], "ugyanaz a szám, nem új");
    assert_eq!(h.seeks(), [(0, 0.0)], "újra az elejéről");
    let got = pack::unpack(&h.mem.bytes(), 16, F32);
    let k = got.len() - a.len();
    assert_eq!(&got[..k], &a[..k]);
    assert_eq!(&got[k..], &a[..]);
}

#[test]
fn pause_release_and_resume_lose_nothing() {
    let rate = 48_000;
    let a = noise(2 * 3 * rate, 24, 13);
    let file = wav_file("h", rate as u32, 24, &a);
    let mut h = Harness::new(Some(10.0), HoldPolicy::For(Duration::from_millis(50)));
    h.player.load(vec![file], 0);
    h.wait_track(0);
    h.player.pause();
    h.wait_state(PlayState::Paused);
    h.wait("elengedés", |e| *e == Event::DeviceReleased);
    assert_eq!(h.player.status().state, PlayState::Paused);
    h.player.play();
    h.wait_state(PlayState::Ended);

    assert_eq!(h.mem.opens().len(), 2, "folytatáskor újranyitotta");
    assert_eq!(h.mem.bytes(), packed(&[(&a, 24)]), "semmi nem veszett el és nem ismétlődött");
}

#[test]
fn hold_forever_keeps_the_device() {
    let a = noise(2 * 4000, 16, 14);
    let mut h = Harness::new(None, HoldPolicy::Forever);
    h.player.load(vec![wav_file("k", 44_100, 16, &a)], 0);
    h.wait_state(PlayState::Ended);
    std::thread::sleep(Duration::from_millis(100));
    while let Ok(e) = h.events.try_recv() {
        assert_ne!(e, Event::DeviceReleased);
    }
    assert!(!h.mem.log().contains(&Recorded::Closed));
}

#[test]
fn broken_file_is_skipped_without_a_gap() {
    let a = noise(2 * 1234, 16, 15);
    let c = noise(2 * 4321, 16, 16);
    let bad = temp_file("player-bad.flac", b"ez nem hangfajl, csak szoveg");
    let files = vec![wav_file("e-a", 44_100, 16, &a), bad.clone(), wav_file("e-c", 44_100, 16, &c)];
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.load(files, 0);
    h.wait_state(PlayState::Ended);

    assert!(h.seen.iter().any(|e| matches!(e, Event::TrackError { index: 1, .. })));
    assert_eq!(h.started(), [0, 2]);
    assert_eq!(h.mem.opens().len(), 1);
    assert_eq!(h.mem.bytes(), packed(&[(&a, 16), (&c, 16)]));
}

#[test]
fn stop_then_jump_plays_again() {
    let rate = 48_000;
    let a = noise(2 * 2 * rate, 16, 17);
    let b = noise(2 * 1000, 16, 18);
    let files = vec![wav_file("x-a", rate as u32, 16, &a), wav_file("x-b", rate as u32, 16, &b)];
    let mut h = Harness::new(Some(5.0), HoldPolicy::default());
    h.player.load(files, 0);
    h.wait_track(0);
    h.player.stop();
    h.wait_state(PlayState::Stopped);
    assert_eq!(h.player.status().index, None);
    h.player.jump(1);
    h.wait_track(1);
    h.wait_state(PlayState::Ended);
    let got = pack::unpack(&h.mem.bytes(), 16, F32);
    assert_eq!(&got[got.len() - b.len()..], &b[..]);
}

#[test]
fn server_tracks_are_gapless_and_bit_exact() {
    // Két 24/96-os szám a szerverről (HTTP, Range): ugyanazon a kimeneten, hézag nélkül.
    let a = noise(2 * 9001, 24, 31);
    let b = noise(2 * 4003, 24, 32);
    let (ua, _, _) = crate::http::tests::serve(wav(96_000, 24, &a), None);
    let (ub, _, _) = crate::http::tests::serve(wav(96_000, 24, &b), None);
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.set_http(crate::http::tests::opts());
    h.player.load([Location::Url(ua.clone()), Location::Url(ub)], 0);
    h.wait_state(PlayState::Ended);
    assert_eq!(h.started(), [0, 1]);
    assert_eq!(h.segments().len(), 1, "egy megnyitás: hézagmentes");
    assert_eq!(h.mem.bytes(), packed(&[(&a, 24), (&b, 24)]));
    assert!(h.seen.iter().any(|e| matches!(e, Event::TrackStarted { track, .. } if track.location == Location::Url(ua.clone()))));
}

#[test]
fn server_errors_skip_to_the_next_track() {
    let a = noise(2 * 500, 16, 33);
    let (ua, _, _) = crate::http::tests::serve(wav(44_100, 16, &a), None);
    let mut h = Harness::new(None, HoldPolicy::default());
    // Token nélkül a szerver 401-et ad; a helyi fájl utána megy.
    h.player.load([Location::Url(ua), Location::File(wav_file("se-b", 44_100, 16, &a))], 0);
    h.wait_state(PlayState::Ended);
    let err = h.seen.iter().find_map(|e| if let Event::TrackError { index, message, .. } = e { Some((*index, message.clone())) } else { None });
    let (index, message) = err.expect("hibaesemény");
    assert_eq!(index, 0);
    assert!(message.contains("401"), "{message}");
    assert_eq!(h.started(), [1]);
    assert_eq!(h.mem.bytes(), packed(&[(&a, 16)]));
}

#[test]
fn append_after_end_continues() {
    let a = noise(2 * 900, 16, 19);
    let b = noise(2 * 700, 16, 20);
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.load(vec![wav_file("a-a", 44_100, 16, &a)], 0);
    h.wait_state(PlayState::Ended);
    h.player.append(vec![wav_file("a-b", 44_100, 16, &b)]);
    h.wait_track(1);
    h.wait_state(PlayState::Ended);
    assert_eq!(h.mem.bytes(), packed(&[(&a, 16), (&b, 16)]));
}

#[test]
fn set_upcoming_replaces_next_without_interrupting() {
    // Hosszú szám: a dekódoló még ezen dolgozik, amikor a „Következik” megváltozik.
    let rate = 48_000;
    let a = noise(2 * 6 * rate, 16, 40);
    let b = noise(2 * rate / 2, 16, 41);
    let c = noise(2 * rate / 3, 16, 42);
    let (fa, fb, fc) = (wav_file("q-a", rate as u32, 16, &a), wav_file("q-b", rate as u32, 16, &b), wav_file("q-c", rate as u32, 16, &c));
    let mut h = Harness::new(Some(10.0), HoldPolicy::default());
    h.player.load(vec![fa, fb], 0);
    h.wait_track(0);
    h.player.set_upcoming(0, vec![fc]);
    h.wait_state(PlayState::Ended);
    assert_eq!(h.started(), [0, 1]);
    assert!(h.seeks().is_empty(), "nem kellett újra dekódolni");
    assert_eq!(h.mem.bytes(), packed(&[(&a, 16), (&c, 16)]), "a szóló szám végig, utána az új következő");
}

#[test]
fn set_upcoming_redecodes_when_next_was_already_decoded() {
    // Rövid szám: a dekódoló már a következőnél jár, annak az adatát el kell dobni.
    let rate = 48_000;
    let a = noise(2 * rate / 2, 16, 43);
    let b = noise(2 * 2 * rate, 16, 44);
    let c = noise(2 * rate / 3, 16, 45);
    let (fa, fb, fc) = (wav_file("r-a", rate as u32, 16, &a), wav_file("r-b", rate as u32, 16, &b), wav_file("r-c", rate as u32, 16, &c));
    let mut h = Harness::new(Some(2.0), HoldPolicy::default());
    h.player.load(vec![fa, fb], 0);
    h.wait_track(0);
    h.player.set_upcoming(0, vec![fc]);
    h.wait_state(PlayState::Ended);
    assert_eq!(h.started(), [0, 1], "a b nem szólalt meg");
    let got = pack::unpack(&h.mem.bytes(), 16, F32);
    let (head, tail) = got.split_at(got.len() - c.len());
    assert_eq!(tail, &c[..], "a végén pontosan a c");
    assert!(head.len() >= a.len() && head.starts_with(&a[..2000]) && head.ends_with(&a[a.len() - 2000..]), "előtte az a, végig");
    assert!(!head.windows(64).any(|w| w == &b[..64]), "a b eleje sem ment ki");
}

#[test]
fn set_upcoming_restarts_when_the_playing_track_is_replaced() {
    let rate = 48_000;
    let a = noise(2 * rate / 10, 16, 46);
    let b = noise(2 * 5 * rate, 16, 47);
    let c = noise(2 * rate / 3, 16, 48);
    let (fa, fb, fc) = (wav_file("t-a", rate as u32, 16, &a), wav_file("t-b", rate as u32, 16, &b), wav_file("t-c", rate as u32, 16, &c));
    let mut h = Harness::new(Some(10.0), HoldPolicy::default());
    h.player.load(vec![fa, fb], 0);
    h.wait_track(1);
    // A felület még az első számnál tartott, amikor kivette a másodikat a sorból.
    h.player.set_upcoming(0, vec![fc]);
    h.wait_state(PlayState::Ended);
    assert_eq!(h.started(), [0, 1, 1], "a helyére került szám az elejéről indul");
    assert!(pack::unpack(&h.mem.bytes(), 16, F32).ends_with(&c));
}

#[test]
fn set_upcoming_after_end_continues() {
    let a = noise(2 * 900, 16, 49);
    let b = noise(2 * 700, 16, 50);
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.load(vec![wav_file("u2-a", 44_100, 16, &a)], 0);
    h.wait_state(PlayState::Ended);
    h.player.set_upcoming(0, vec![wav_file("u2-b", 44_100, 16, &b)]);
    h.wait_track(1);
    h.wait_state(PlayState::Ended);
    assert_eq!(h.mem.bytes(), packed(&[(&a, 16), (&b, 16)]));
}

#[test]
fn unsupported_rate_reports_error_and_continues() {
    let a = noise(2 * 500, 16, 21);
    let b = noise(2 * 600, 16, 22);
    let mut mem_refusing = MemoryBackend::new();
    mem_refusing.refuse_rates = vec![22_050];
    let (player, events) = Player::new(Arc::new(mem_refusing.clone()), PlayerConfig::default());
    player.load(vec![wav_file("u-a", 22_050, 16, &a), wav_file("u-b", 44_100, 16, &b)], 0);
    let mut errors = 0;
    let end = Instant::now() + TIMEOUT;
    loop {
        match events.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(Event::TrackError { index: 0, .. }) => errors += 1,
            Ok(Event::State(PlayState::Ended)) => break,
            Ok(_) => {}
            Err(_) => panic!("nem ért véget"),
        }
    }
    assert_eq!(errors, 1);
    assert_eq!(mem_refusing.bytes(), packed(&[(&b, 16)]));
}

/// A `got` és a `want` csak egy legfeljebb `max` hosszú, csillapított szakaszban térhet el,
/// ami a `from` indexnél kezdődik vagy ott ér véget. Visszaadja az eltérő tartományt.
fn attenuated_run(got: &[i32], want: &[i32]) -> Option<(usize, usize)> {
    let first = got.iter().zip(want).position(|(g, w)| g != w)?;
    let last = got.iter().zip(want).rposition(|(g, w)| g != w).unwrap();
    for i in first..=last {
        assert!(got[i].abs() <= want[i].abs() + 256, "{i}: {} > {}", got[i], want[i]);
    }
    Some((first, last))
}

#[test]
fn seek_fades_out_old_and_fades_in_new() {
    let rate = 48_000;
    let s = noise(2 * 4 * rate, 24, 30);
    let file = wav_file("sf", rate as u32, 24, &s);
    let mut h = Harness::with_fade(Some(10.0), HoldPolicy::default(), Duration::from_millis(10));
    h.player.load(vec![file], 0);
    h.wait_track(0);
    std::thread::sleep(Duration::from_millis(30));
    h.player.seek(2.0);
    h.wait_state(PlayState::Ended);

    let got = pack::unpack(&h.mem.bytes(), 24, F32);
    let tail = &s[2 * 2 * rate..];
    let fade = 2 * rate / 100; // 10 ms, sztereó minták
    let k = got.len() - tail.len();
    // A tekerés előtti rész: legfeljebb az utolsó 10 ms halkult le, a vége szinte csend.
    let (a, b) = attenuated_run(&got[..k], &s[..k]).expect("volt lehalkítás");
    assert_eq!(b, k - 1, "a lehalkítás a tekerés előtt ér véget");
    assert!(k - a <= fade);
    assert!(got[k - 2..k].iter().all(|v| v.abs() < 200_000), "a régi hang vége szinte csend");
    // A tekerés utáni rész: az első 10 ms felhangosodik, utána bitre pontos.
    let (c, d) = attenuated_run(&got[k..], tail).expect("volt felhangosítás");
    assert_eq!(c, 0);
    assert!(d < fade);
    assert_eq!(&got[k + fade..], &tail[fade..], "a felhangosítás után bit-pontos");
}

#[test]
fn pause_fades_and_resume_fades_in_without_losing_frames() {
    let rate = 48_000;
    let s = noise(2 * 3 * rate, 24, 31);
    let file = wav_file("pf", rate as u32, 24, &s);
    let mut h = Harness::with_fade(Some(10.0), HoldPolicy::Forever, Duration::from_millis(10));
    h.player.load(vec![file], 0);
    h.wait_track(0);
    std::thread::sleep(Duration::from_millis(30));
    h.player.pause();
    h.wait_state(PlayState::Paused);
    std::thread::sleep(Duration::from_millis(30));
    h.player.play();
    h.wait_state(PlayState::Ended);

    let got = pack::unpack(&h.mem.bytes(), 24, F32);
    assert_eq!(got.len(), s.len(), "a szünet nem hagy ki és nem ismétel keretet");
    let fade = 2 * rate / 100;
    let (a, b) = attenuated_run(&got, &s).expect("volt halkítás");
    assert!(b - a < 2 * fade + 2, "csak a szünet körüli 2 × 10 ms változott ({a}..{b})");
}

#[test]
fn natural_track_change_is_untouched_with_fades_enabled() {
    let a = noise(2 * 1001, 16, 32);
    let b = noise(2 * 999, 16, 33);
    let mut h = Harness::with_fade(None, HoldPolicy::default(), Duration::from_millis(10));
    h.player.load(vec![wav_file("nf-a", 44_100, 16, &a), wav_file("nf-b", 44_100, 16, &b)], 0);
    h.wait_state(PlayState::Ended);
    assert_eq!(h.mem.bytes(), packed(&[(&a, 16), (&b, 16)]), "hézagmentes váltásnál nincs halkítás");
}

#[test]
fn shared_output_converts_dsd_and_reduces_bit_depth() {
    use crate::bitperfect::Reason;
    // DSD64 → 88,2 kHz PCM, utána egy 24 bites 88,2 kHz-es szám ugyanazon a megosztott, 16 bites
    // kimeneten (mint az Android 10–11 keverője): egy megnyitás, a jelút megmondja, miért nem
    // bit-perfect.
    let quiet = vec![crate::dop::DSD_SILENCE; 4096 * 4];
    let dsd = temp_file("player-s.dsf", &testfiles::dsf(2_822_400, &[quiet.clone(), quiet], 4096));
    let pcm = noise(2 * 500, 24, 9);
    let files = vec![dsd, wav_file("s-b", 88_200, 24, &pcm)];
    let mut mem = MemoryBackend::new();
    mem.shared = Some(DeviceFormat::new(16, 16));
    let config = PlayerConfig { position_interval: Duration::from_millis(10), ..Default::default() };
    let (player, events) = Player::new(Arc::new(mem.clone()), config);
    let mut h = Harness { mem, player, events, seen: Vec::new() };
    h.player.load(files, 0);
    h.wait_state(PlayState::Ended);

    let opens = h.mem.opens();
    assert_eq!(opens.len(), 1, "azonos ráta: egy megnyitás, hézag nélkül");
    assert!(opens[0].shared && !opens[0].dop && opens[0].rate == 88_200);
    let started: Vec<_> = h
        .seen
        .iter()
        .filter_map(|e| match e {
            Event::TrackStarted { track, verdict, .. } => Some((track.info.kind, verdict.reasons.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(started.len(), 2);
    assert_eq!(started[0].0, crate::SampleKind::Dsd { rate: 2_822_400 }, "a felület az eredeti formátumot látja");
    assert_eq!(started[0].1, [Reason::SharedMode, Reason::DsdConvertedToPcm]);
    assert_eq!(started[1].1, [Reason::SharedMode, Reason::BitDepthReduced { from: 24, to: 16 }]);
    let frames = h.mem.bytes().len() / 4;
    assert_eq!(frames, 4096 * 4 * 8 / 32 + 500);
}


// ---- Automix ----

fn transition(from: &std::path::Path, to: &std::path::Path, out_at: f64, in_at: f64, length: f64, tempo: Option<(f64, f64)>) -> Transition {
    Transition {
        from: Location::from(from.to_path_buf()),
        to: Location::from(to.to_path_buf()),
        out_at,
        in_at,
        length,
        curve: Curve::EqualPower,
        tempo,
    }
}

impl Harness {
    fn transitions(&self) -> Vec<(Option<usize>, usize, f64)> {
        self.seen
            .iter()
            .filter_map(|e| if let Event::Transition { from, to, secs } = e { Some((*from, *to, *secs)) } else { None })
            .collect()
    }

    fn verdicts(&self) -> Vec<(usize, String)> {
        self.seen
            .iter()
            .filter_map(|e| match e {
                Event::TrackStarted { track, verdict, .. } => Some((track.index, verdict.chip_text())),
                Event::PathChanged { index, verdict } => Some((*index, verdict.chip_text())),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn automix_mixes_only_the_transition() {
    let rate = 44_100usize;
    let a = noise(2 * 3 * rate, 16, 11);
    let b = noise(2 * 3 * rate, 16, 12);
    let (fa, fb) = (wav_file("amx-ma", 44_100, 16, &a), wav_file("amx-mb", 44_100, 16, &b));
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.set_transitions(vec![transition(&fa, &fb, 1.5, 0.25, 1.0, None)]);
    h.player.load(vec![fa, fb], 0);
    h.wait_state(PlayState::Ended);

    assert_eq!(h.transitions(), [(Some(0), 1, 1.0)]);
    assert_eq!(h.verdicts(), [(0, "Bit-perfect".to_string()), (1, "Automix · PCM".into()), (1, "Bit-perfect".into())]);
    assert_eq!(h.mem.opens().len(), 1, "nincs újranyitás");
    let out = h.mem.bytes();
    let bpf = 2 * F32.bytes_per_sample();
    // Az átmenet előtt a kimenő, utána a bejövő szám bájtra pontosan.
    let before = packed(&[(&a[..2 * rate * 3 / 2], 16)]);
    let after = packed(&[(&b[2 * (rate / 4 + rate)..], 16)]);
    assert_eq!(out.len(), before.len() + rate * bpf + after.len());
    assert_eq!(&out[..before.len()], &before[..]);
    assert_eq!(&out[out.len() - after.len()..], &after[..]);
    // Közben a kettő keveréke: az elején még szinte csak a kimenő, a végén szinte csak a bejövő.
    let mid = pack::unpack(&out[before.len()..before.len() + rate * bpf], 16, F32);
    let near = |x: i32, y: i32| (x - y).abs() < 600;
    assert!(near(mid[0], a[2 * rate * 3 / 2]));
    assert!(near(mid[mid.len() - 1], b[2 * (rate / 4 + rate) - 1]));
    // A pozíció a végén a bejövő szám vége.
    let last = h.seen.iter().rev().find_map(|e| if let Event::Position { index: 1, secs } = e { Some(*secs) } else { None });
    assert!((last.unwrap() - 3.0).abs() < 0.01, "{last:?}");
}

#[test]
fn automix_tempo_bends_and_then_continues_bit_exact() {
    let rate = 44_100usize;
    let a = noise(2 * 4 * rate, 24, 13);
    let b = noise(2 * 6 * rate, 24, 14);
    let (fa, fb) = (wav_file("amx-ta", 44_100, 24, &a), wav_file("amx-tb", 44_100, 24, &b));
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.set_transitions(vec![transition(&fa, &fb, 2.0, 0.0, 2.0, Some((120.0, 124.0)))]);
    h.player.load(vec![fa, fb], 0);
    h.wait_state(PlayState::Ended);

    assert_eq!(h.transitions(), [(Some(0), 1, 2.0)]);
    let out = h.mem.bytes();
    let before = packed(&[(&a[..2 * 2 * rate], 24)]);
    assert_eq!(&out[..before.len()], &before[..], "az átmenetig érintetlen");
    // A bejövő szám az átmenet után a saját mintáival folytatódik: az utolsó 3 másodperc pontos.
    let tail = packed(&[(&b[2 * 3 * rate..], 24)]);
    assert_eq!(&out[out.len() - tail.len()..], &tail[..], "utána bit-perfect");
    // A bejövő (124 BPM) eleinte a kimenő 120-as tempójában szól, és a rámpán (az átmenet
    // háromnegyede, 1,5 mp) gyorsul vissza a sajátjára: átlagosan 0,984-es sebesség, így a
    // kimenet kb. 0,024 mp-cel hosszabb az eredeti 2 + 6 másodpercnél.
    let secs = out.len() as f64 / (2.0 * 4.0) / rate as f64;
    assert!((secs - 8.024).abs() < 0.01, "{secs}");
    // A pozíció a végén mégis a bejövő szám valódi vége (az átmenet végén igazodik).
    let last = h.seen.iter().rev().find_map(|e| if let Event::Position { index: 1, secs } = e { Some(*secs) } else { None });
    assert!((last.unwrap() - 6.0).abs() < 0.01, "{last:?}");
    assert_eq!(h.verdicts().last().unwrap(), &(1, "Bit-perfect".to_string()));
}

#[test]
fn automix_needs_the_same_output_format() {
    let a = noise(2 * 44_100 * 2, 16, 15);
    let b = noise(2 * 48_000 * 2, 16, 16);
    let (fa, fb) = (wav_file("amx-ra", 44_100, 16, &a), wav_file("amx-rb", 48_000, 16, &b));
    let mut h = Harness::new(None, HoldPolicy::default());
    h.player.set_transitions(vec![transition(&fa, &fb, 0.5, 0.0, 1.0, None)]);
    h.player.load(vec![fa, fb], 0);
    h.wait_state(PlayState::Ended);
    assert!(h.transitions().is_empty(), "eltérő mintavételnél nincs keverés");
    assert_eq!(h.started(), [0, 1]);
    let segs = h.segments();
    assert_eq!(segs.len(), 2);
    assert_eq!(&segs[0].1[..packed(&[(&a, 16)]).len()], &packed(&[(&a, 16)])[..]);
}

#[test]
fn automix_is_skipped_without_matching_neighbours_and_after_seek() {
    let rate = 44_100usize;
    let a = noise(2 * 3 * rate, 16, 17);
    let b = noise(2 * 3 * rate, 16, 18);
    let c = noise(2 * rate, 16, 19);
    let (fa, fb, fc) = (wav_file("amx-sa", 44_100, 16, &a), wav_file("amx-sb", 44_100, 16, &b), wav_file("amx-sc", 44_100, 16, &c));
    let mut h = Harness::new(None, HoldPolicy::default());
    // Az A → C átmenet nem érvényes, mert a sorban A után B jön.
    h.player.set_transitions(vec![transition(&fa, &fc, 1.0, 0.0, 1.0, None)]);
    h.player.load(vec![fa, fb, fc], 0);
    h.wait_state(PlayState::Ended);
    assert!(h.transitions().is_empty());
    assert_eq!(h.mem.bytes(), packed(&[(&a, 16), (&b, 16), (&c, 16)]), "hézagmentes, érintetlen");
}

#[test]
fn seeking_during_a_transition_restores_the_path() {
    let rate = 44_100usize;
    let a = noise(2 * 3 * rate, 16, 20);
    let b = noise(2 * 4 * rate, 16, 21);
    let (fa, fb) = (wav_file("amx-ka", 44_100, 16, &a), wav_file("amx-kb", 44_100, 16, &b));
    let mut h = Harness::new(Some(4.0), HoldPolicy::default());
    h.player.set_transitions(vec![transition(&fa, &fb, 0.5, 0.0, 2.0, None)]);
    h.player.load(vec![fa, fb], 0);
    h.wait("átmenet", |e| matches!(e, Event::Transition { .. }));
    h.player.seek(2.5);
    h.wait("jelút", |e| matches!(e, Event::PathChanged { .. }));
    assert_eq!(h.verdicts().last().unwrap(), &(1, "Bit-perfect".to_string()));
    assert!(h.seeks().iter().any(|(i, s)| *i == 1 && (s - 2.5).abs() < 0.01));
}

#[test]
fn surround_source_is_downmixed_in_exclusive_mode_on_a_stereo_device() {
    // 5.1-es, 32 bites forrás sztereó eszközön: nem a rendszer keverőjén át (megosztott mód),
    // hanem a motor keveri le, kizárólagos módban, és a jelút ezt jelzi.
    let rate = 48_000u32;
    let frames = rate as usize / 2;
    let mut s = Vec::with_capacity(frames * 6);
    for i in 0..frames {
        let v = ((i % 200) as i32 - 100) << 20;
        // FL FR FC LFE BL BR: csak a bal első és a középső szól.
        s.extend_from_slice(&[v, 0, v, 1 << 30, 0, 0]);
    }
    let file = temp_file("player-surround.wav", &wav_multi(rate, 32, 6, &s));
    let mut mem = MemoryBackend::new();
    mem.max_channels = Some(2);
    let (player, events) = Player::new(Arc::new(mem.clone()), PlayerConfig::default());
    player.load(vec![file], 0);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut verdict = None;
    loop {
        match events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Event::TrackStarted { verdict: v, .. }) => verdict = Some(v),
            Ok(Event::State(PlayState::Ended)) => break,
            Ok(_) => {}
            Err(e) => panic!("nem ért véget: {e:?}"),
        }
    }
    let opened = mem.opens();
    assert_eq!(opened.len(), 1);
    let f = opened[0];
    assert_eq!((f.channels, f.downmix_from, f.shared), (2, Some(6), false), "{f}");
    let v = verdict.expect("indult");
    assert!(v.reasons.iter().any(|r| matches!(r, crate::bitperfect::Reason::Downmix { from: 6, to: 2 })), "{:?}", v.reasons);
    assert!(!v.reasons.contains(&crate::bitperfect::Reason::SharedMode));
    let got = pack::unpack(&mem.bytes(), u32::from(f.format.valid_bits), f.format);
    assert_eq!(got.len(), frames * 2, "sztereó keretek");
    // Bal: (FL + 0,707·FC) / 2,414, 32 → 24 bit; jobb: 0,707·FC / 2,414. Az LFE kimarad.
    let h = std::f64::consts::FRAC_1_SQRT_2;
    for (i, pair) in got.as_chunks::<2>().0.iter().enumerate().step_by(997) {
        let v = f64::from(((i % 200) as i32 - 100) << 20) / 256.0;
        let (l, r) = ((v * (1.0 + h) / (1.0 + 2.0 * h)).round() as i32, (v * h / (1.0 + 2.0 * h)).round() as i32);
        assert!((pair[0] - l).abs() <= 1 && (pair[1] - r).abs() <= 1, "{i}: {pair:?} != [{l}, {r}]");
    }
}
