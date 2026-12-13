//! DSD → PCM átalakítás, ahol a DSD nem mehet át változatlanul (pl. Androidon a rendszer
//! keverőjén át, bit-perfect USB nélkül). Ilyenkor a jelút „DSD → PCM”-et mutat.
//!
//! Két lépcsős decimáló FIR szűrő, lineáris fázissal (Kaiser-ablakos sinc, ~100 dB elnyomás):
//!
//! 1. **DSD → a ráta nyolcada** (DSD64-nél 352,8 kHz): 96 együttható, bájtonkénti táblázatokkal
//!    (12 tábla × 256 érték), így egy bájt nyolc bitje egyetlen kikereséssel megy.
//! 2. **→ 88,2 vagy 96 kHz:** a decimálás arányával arányos hosszú szűrő, 40 kHz-es vágással;
//!    a 20 kHz alatti sávba visszahajló zajt elnyomja.
//!
//! A kimenet 24 bites PCM. A teljes kitérésű DSD a teljes PCM-skálára kerül; a szabványos
//! DSD-szint (50%-os moduláció) így kb. −6 dBFS, tehát nincs túlvezérlés.

use crate::format::{SampleKind, StreamInfo};
use crate::source::{AudioSource, Chunk};
use crate::{Error, Result};

const STAGE1_BYTES: usize = 12;
const STAGE1_TAPS: usize = STAGE1_BYTES * 8;
/// A második lépcső hossza a decimálás arányának ennyiszerese.
const STAGE2_TAPS_PER_RATIO: usize = 24;
/// A második lépcső vágási frekvenciája.
const STAGE2_CUTOFF_HZ: f64 = 40_000.0;
/// Az első lépcső vágása a DSD ráta arányában (DSD64-nél 150 kHz).
const STAGE1_CUTOFF: f64 = 150_000.0 / 2_822_400.0;
/// Kaiser-ablak β-ja ~100 dB elnyomáshoz.
const KAISER_BETA: f64 = 10.06;
const PCM_BITS: u32 = 24;
const PCM_MAX: f32 = ((1 << (PCM_BITS - 1)) - 1) as f32;

/// DSD forrásból 24 bites PCM forrás.
pub struct DsdToPcm {
    inner: Box<dyn AudioSource>,
    original: StreamInfo,
    info: StreamInfo,
    /// A második lépcső decimálási aránya (a teljes arány ennek nyolcszorosa).
    ratio2: usize,
    tables: Vec<[f32; 256]>,
    taps2: Vec<f32>,
    channels: Vec<ChannelState>,
    /// Hány első lépcsős minta jött a legutóbbi kimeneti minta óta.
    phase: usize,
    out: Vec<i32>,
}

struct ChannelState {
    /// Az utolsó [`STAGE1_BYTES`] bájt kétszer egymás után (így mindig összefüggő szelet).
    bytes: [u8; 2 * STAGE1_BYTES],
    bpos: usize,
    /// Az első lépcső utolsó kimenetei, szintén kétszer.
    hist: Vec<f32>,
    hpos: usize,
}

impl ChannelState {
    fn new(n2: usize, fill: u8, level: f32) -> Self {
        Self { bytes: [fill; 2 * STAGE1_BYTES], bpos: 0, hist: vec![level; 2 * n2], hpos: 0 }
    }
}

impl DsdToPcm {
    pub fn new(inner: Box<dyn AudioSource>) -> Result<Self> {
        let original = inner.info().clone();
        let SampleKind::Dsd { rate } = original.kind else {
            return Err(Error::FormatNotSupported("DSD → PCM: a forrás nem DSD".into()));
        };
        let rate1 = rate / 8;
        // 88,2 kHz (a 44,1-es családban) vagy 96 kHz (a 48-asban).
        let target = if rate % 44_100 == 0 { 88_200 } else { 96_000 };
        let ratio2 = (rate1 / target).max(1) as usize;
        let out_rate = rate1 / ratio2 as u32;

        let h1 = lowpass(STAGE1_TAPS, STAGE1_CUTOFF);
        let tables = (0..STAGE1_BYTES)
            .map(|k| {
                let mut t = [0f32; 256];
                for (b, v) in t.iter_mut().enumerate() {
                    *v = (0..8).map(|i| if (b >> i) & 1 == 1 { h1[8 * k + i] } else { -h1[8 * k + i] }).sum::<f64>()
                        as f32;
                }
                t
            })
            .collect::<Vec<_>>();
        let n2 = STAGE2_TAPS_PER_RATIO * ratio2;
        let taps2 = lowpass(n2, STAGE2_CUTOFF_HZ / f64::from(rate1)).into_iter().map(|v| v as f32).collect();

        let info = StreamInfo {
            sample_rate: out_rate,
            channels: original.channels,
            kind: SampleKind::Pcm { bits: PCM_BITS },
            total_frames: original.total_frames.map(|f| f / (8 * ratio2 as u64)),
            codec: original.codec.clone(),
        };
        let mut s = Self {
            inner,
            original,
            info,
            ratio2,
            tables,
            taps2,
            channels: Vec::new(),
            phase: 0,
            out: Vec::new(),
        };
        s.reset();
        Ok(s)
    }

    /// A szűrők alaphelyzetbe, DSD-csenddel feltöltve (tekeréskor is).
    fn reset(&mut self) {
        let silence = crate::dop::DSD_SILENCE;
        let level: f32 = self.tables.iter().map(|t| t[usize::from(silence)]).sum();
        let n2 = self.taps2.len();
        self.channels = (0..usize::from(self.original.channels)).map(|_| ChannelState::new(n2, silence, level)).collect();
        self.phase = 0;
    }

    /// Egy csatornánként összefésült DSD-darab feldolgozása az `out` végére.
    fn process(&mut self, bytes: &[u8]) {
        let nch = self.channels.len();
        let n2 = self.taps2.len();
        for frame in bytes.chunks_exact(nch) {
            for (c, &b) in frame.iter().enumerate() {
                let ch = &mut self.channels[c];
                ch.bytes[ch.bpos] = b;
                ch.bytes[ch.bpos + STAGE1_BYTES] = b;
                ch.bpos = (ch.bpos + 1) % STAGE1_BYTES;
                // A legújabb bájt a szelet végén; a k-adik tábla a k-val korábbi bájté.
                let window = &ch.bytes[ch.bpos..ch.bpos + STAGE1_BYTES];
                let y: f32 = self.tables.iter().enumerate().map(|(k, t)| t[usize::from(window[STAGE1_BYTES - 1 - k])]).sum();
                ch.hist[ch.hpos] = y;
                ch.hist[ch.hpos + n2] = y;
                ch.hpos = (ch.hpos + 1) % n2;
            }
            self.phase += 1;
            if self.phase == self.ratio2 {
                self.phase = 0;
                for ch in &self.channels {
                    // A szűrő szimmetrikus, így az irány mindegy.
                    let window = &ch.hist[ch.hpos..ch.hpos + n2];
                    let v: f32 = window.iter().zip(&self.taps2).map(|(a, b)| a * b).sum();
                    self.out.push((v * PCM_MAX).round().clamp(-PCM_MAX - 1.0, PCM_MAX) as i32);
                }
            }
        }
    }
}

impl AudioSource for DsdToPcm {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn original_info(&self) -> &StreamInfo {
        &self.original
    }

    fn next_chunk(&mut self) -> Result<Option<Chunk<'_>>> {
        self.out.clear();
        while self.out.is_empty() {
            let bytes = match self.inner.next_chunk()? {
                None => return Ok(None),
                Some(Chunk::Dsd(b)) => b.to_vec(),
                Some(Chunk::Pcm(_)) => return Err(Error::Decode("DSD → PCM: PCM adat a DSD forrásból".into())),
            };
            self.process(&bytes);
        }
        Ok(Some(Chunk::Pcm(&self.out)))
    }

    fn seek(&mut self, frame: u64) -> Result<u64> {
        let total = 8 * self.ratio2 as u64;
        let actual = self.inner.seek(frame * total)?;
        self.reset();
        Ok(actual / total)
    }
}

/// Lineáris fázisú aluláteresztő FIR (`cutoff`: a mintavétel arányában), egységnyi DC-erősítéssel.
fn lowpass(n: usize, cutoff: f64) -> Vec<f64> {
    let mid = (n as f64 - 1.0) / 2.0;
    let i0b = bessel_i0(KAISER_BETA);
    let mut h: Vec<f64> = (0..n)
        .map(|i| {
            let x = i as f64 - mid;
            let sinc = if x == 0.0 {
                2.0 * cutoff
            } else {
                (2.0 * std::f64::consts::PI * cutoff * x).sin() / (std::f64::consts::PI * x)
            };
            let r = 2.0 * i as f64 / (n as f64 - 1.0) - 1.0;
            sinc * bessel_i0(KAISER_BETA * (1.0 - r * r).max(0.0).sqrt()) / i0b
        })
        .collect();
    let sum: f64 = h.iter().sum();
    h.iter_mut().for_each(|v| *v /= sum);
    h
}

/// Módosított Bessel-függvény (első fajú, nulladrendű), sorfejtéssel.
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-12 {
        term *= (x / (2.0 * k)) * (x / (2.0 * k));
        sum += term;
        k += 1.0;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Memóriabeli DSD forrás: csatornánként összefésült bájtok.
    struct Mem {
        info: StreamInfo,
        data: Vec<u8>,
        pos: usize,
    }

    impl AudioSource for Mem {
        fn info(&self) -> &StreamInfo {
            &self.info
        }
        fn next_chunk(&mut self) -> Result<Option<Chunk<'_>>> {
            if self.pos >= self.data.len() {
                return Ok(None);
            }
            let end = (self.pos + 8192).min(self.data.len());
            let s = &self.data[self.pos..end];
            self.pos = end;
            Ok(Some(Chunk::Dsd(s)))
        }
        fn seek(&mut self, frame: u64) -> Result<u64> {
            let ch = usize::from(self.info.channels);
            let byte = (frame / 8) as usize;
            self.pos = (byte * ch).min(self.data.len());
            Ok(byte as u64 * 8)
        }
    }

    /// Másodrendű szigma-delta modulátorral DSD64 sztereó jel a `f` függvényből (−1…1).
    fn modulate(secs: f64, f: impl Fn(f64) -> f64) -> Mem {
        let rate = 2_822_400u32;
        let n = (secs * f64::from(rate)) as usize / 8 * 8;
        let mut data = vec![0u8; n / 8 * 2];
        for c in 0..2 {
            let (mut i1, mut i2, mut y) = (0.0f64, 0.0f64, 0.0f64);
            for m in 0..n {
                let x = f(m as f64 / f64::from(rate));
                i1 += x - y;
                i2 += i1 - y;
                y = if i2 >= 0.0 { 1.0 } else { -1.0 };
                if y > 0.0 {
                    data[(m / 8) * 2 + c] |= 0x80 >> (m % 8);
                }
            }
        }
        let info = StreamInfo {
            sample_rate: rate,
            channels: 2,
            kind: SampleKind::Dsd { rate },
            total_frames: Some(n as u64),
            codec: "dsf".into(),
        };
        Mem { info, data, pos: 0 }
    }

    fn collect(src: &mut DsdToPcm) -> Vec<i32> {
        let mut all = Vec::new();
        while let Some(Chunk::Pcm(s)) = src.next_chunk().unwrap() {
            all.extend_from_slice(s);
        }
        all
    }

    #[test]
    fn dsd64_bol_88_khz_24_bit() {
        let src = DsdToPcm::new(Box::new(modulate(0.1, |_| 0.0))).unwrap();
        assert_eq!(src.info().sample_rate, 88_200);
        assert_eq!(src.info().kind, SampleKind::Pcm { bits: 24 });
        assert_eq!(src.original_info().kind, SampleKind::Dsd { rate: 2_822_400 });
        assert_eq!(src.info().total_frames, Some(282_240 / 32));
    }

    #[test]
    fn a_szinusz_amplitudoja_es_frekvenciaja_megmarad() {
        let (freq, amp) = (1000.0, 0.5);
        let mut src =
            DsdToPcm::new(Box::new(modulate(0.25, |t| amp * (2.0 * std::f64::consts::PI * freq * t).sin()))).unwrap();
        let pcm = collect(&mut src);
        let rate = 88_200.0;
        // A bal csatorna, a beállás után egész számú periódus.
        let left: Vec<f64> = pcm.iter().step_by(2).map(|&v| f64::from(v) / f64::from(PCM_MAX)).collect();
        let start = 882;
        let len = 88 * 200; // 200 periódus
        let (mut s, mut c) = (0.0, 0.0);
        for (i, v) in left[start..start + len].iter().enumerate() {
            let ph = 2.0 * std::f64::consts::PI * freq * (start + i) as f64 / rate;
            s += v * ph.sin();
            c += v * ph.cos();
        }
        let measured = 2.0 * (s * s + c * c).sqrt() / len as f64;
        assert!((measured - amp).abs() < 0.01, "amplitúdó: {measured}");
        // A maradék (zaj + torzítás) kicsi.
        let resid: f64 = left[start..start + len]
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let ph = 2.0 * std::f64::consts::PI * freq * (start + i) as f64 / rate;
                let fit = (2.0 * s / len as f64) * ph.sin() + (2.0 * c / len as f64) * ph.cos();
                (v - fit).powi(2)
            })
            .sum::<f64>()
            / len as f64;
        // A maradékban főleg a teszt másodrendű modulátorának 20 kHz feletti zaja van (a szűrő
        // 40 kHz-ig enged); ~58 dB jön ki. Rossz bitsorrend vagy átlapolás ennél sokkal rosszabb.
        let snr = 10.0 * ((amp * amp / 2.0) / resid).log10();
        assert!(snr > 50.0, "jel/zaj: {snr:.1} dB");
    }

    #[test]
    fn a_dsd_csend_nulla_a_teljes_kiteres_nem_csordul_tul() {
        let info = StreamInfo {
            sample_rate: 2_822_400,
            channels: 2,
            kind: SampleKind::Dsd { rate: 2_822_400 },
            total_frames: None,
            codec: "dsf".into(),
        };
        let quiet = Mem { info: info.clone(), data: vec![crate::dop::DSD_SILENCE; 64_000], pos: 0 };
        let pcm = collect(&mut DsdToPcm::new(Box::new(quiet)).unwrap());
        assert!(pcm.iter().all(|v| v.abs() < 64), "a csend nem csend");
        let full = Mem { info, data: vec![0xFF; 64_000], pos: 0 };
        let pcm = collect(&mut DsdToPcm::new(Box::new(full)).unwrap());
        let tail = &pcm[pcm.len() / 2..];
        assert!(tail.iter().all(|&v| v > 8_300_000 && v <= PCM_MAX as i32), "{:?}", &tail[..4]);
    }

    #[test]
    fn tekeres_a_kimeneti_keretek_szerint() {
        let mut src = DsdToPcm::new(Box::new(modulate(0.1, |_| 0.0))).unwrap();
        assert_eq!(src.seek(1000).unwrap(), 1000);
        let rest = collect(&mut src);
        assert_eq!(rest.len() / 2, 8820 - 1000);
    }
}
