//! A forrás mintáinak előállítása a kimeneti eszköz bájtformátumában, pontosan annyi
//! keretben, amennyit a kimenet kér. Platformfüggetlen, ezért végponttól végpontig tesztelhető:
//! amit ez ad, az megy változatlanul a hangkártya pufferébe.

use crate::bitperfect::Transport;
use crate::dop::{self, DopEncoder};
use crate::format::SampleKind;
use crate::pack::{self, DeviceFormat};
use crate::source::{AudioSource, Chunk};
use crate::{Error, Result};

enum Mode {
    Pcm,
    Dop(DopEncoder),
}

pub struct Feeder<'a> {
    source: &'a mut dyn AudioSource,
    format: DeviceFormat,
    mode: Mode,
    /// A csomagolandó minták bitmélysége (DoP-nál 24).
    bits: u32,
    channels: usize,
    rate: u32,
    pending: Vec<u8>,
    pos: usize,
    scratch: Vec<i32>,
    eof: bool,
    frames_left: Option<u64>,
}

impl<'a> Feeder<'a> {
    /// `max_secs`: legfeljebb ennyi másodperc a forrásból (teszteléshez), `None` = mind.
    pub fn new(source: &'a mut dyn AudioSource, format: DeviceFormat, max_secs: Option<f64>) -> Result<Self> {
        let info = source.info().clone();
        let channels = usize::from(info.channels);
        let (mode, bits, rate) = match info.kind {
            SampleKind::Pcm { bits } => (Mode::Pcm, bits, info.sample_rate),
            SampleKind::Dsd { rate } => (Mode::Dop(DopEncoder::new(channels)), 24, dop::pcm_rate(rate)),
        };
        if u32::from(format.valid_bits) < bits {
            return Err(Error::FormatNotSupported(format!(
                "{bits} bites adat nem fér el {} formátumban",
                format.label()
            )));
        }
        Ok(Self {
            source,
            format,
            mode,
            bits,
            channels,
            rate,
            pending: Vec::new(),
            pos: 0,
            scratch: Vec::new(),
            eof: false,
            frames_left: max_secs.map(|s| (s * f64::from(rate)).round() as u64),
        })
    }

    /// A kimenethez szükséges mintavétel (DoP-nál a DSD ráta tizenhatoda).
    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// A csomagolt minták bitmélysége (PCM: a forrásé, DoP: 24).
    pub fn bits(&self) -> u32 {
        self.bits
    }

    pub fn transport(&self) -> Transport {
        match self.mode {
            Mode::Pcm => Transport::Pcm { rate: self.rate, valid_bits: u32::from(self.format.valid_bits) },
            Mode::Dop(_) => Transport::Dop,
        }
    }

    pub fn bytes_per_frame(&self) -> usize {
        self.channels * self.format.bytes_per_sample()
    }

    /// Elfogyott-e a forrás és a puffer.
    pub fn finished(&self) -> bool {
        self.eof && self.pos >= self.pending.len()
    }

    /// Pontosan `frames` keretet fűz az `out` végéhez. A forrás vége után csenddel tölt ki.
    /// Visszaadja, hány keret volt valódi hang.
    pub fn fill(&mut self, frames: usize, out: &mut Vec<u8>) -> Result<usize> {
        let bpf = self.bytes_per_frame();
        let want = frames * bpf;
        let mut written = 0;
        while written < want {
            if self.pos >= self.pending.len() {
                if self.eof || !self.refill()? {
                    break;
                }
                continue;
            }
            let n = (want - written).min(self.pending.len() - self.pos);
            out.extend_from_slice(&self.pending[self.pos..self.pos + n]);
            self.pos += n;
            written += n;
        }
        debug_assert_eq!(written % bpf, 0);
        let real = written / bpf;
        if real < frames {
            self.silence(frames - real, out)?;
        }
        Ok(real)
    }

    /// `frames` keret csend: PCM-nél nulla, DoP-nál DSD csend (a DAC DSD módban marad).
    pub fn silence(&mut self, frames: usize, out: &mut Vec<u8>) -> Result<()> {
        match &mut self.mode {
            Mode::Pcm => out.resize(out.len() + frames * self.bytes_per_frame(), 0),
            Mode::Dop(enc) => {
                self.scratch.clear();
                enc.silence(frames, &mut self.scratch);
                pack::pack(&self.scratch, 24, self.format, out)?;
            }
        }
        Ok(())
    }

    /// Új adat a forrásból a pufferbe. `false`, ha elfogyott.
    fn refill(&mut self) -> Result<bool> {
        self.pending.clear();
        self.pos = 0;
        if self.frames_left == Some(0) {
            self.finish_dop()?;
            self.eof = true;
            return Ok(!self.pending.is_empty());
        }
        self.scratch.clear();
        match self.source.next_chunk()? {
            None => {
                self.finish_dop()?;
                self.eof = true;
                return Ok(!self.pending.is_empty());
            }
            Some(Chunk::Pcm(samples)) => {
                if !matches!(self.mode, Mode::Pcm) {
                    return Err(Error::Decode("PCM adat DSD forrásból".into()));
                }
                self.scratch.extend_from_slice(samples);
            }
            Some(Chunk::Dsd(bytes)) => match &mut self.mode {
                Mode::Dop(enc) => enc.encode(bytes, &mut self.scratch),
                Mode::Pcm => return Err(Error::Decode("DSD adat PCM forrásból".into())),
            },
        }
        if let Some(left) = &mut self.frames_left {
            let frames = (self.scratch.len() / self.channels) as u64;
            if frames >= *left {
                self.scratch.truncate(*left as usize * self.channels);
                *left = 0;
            } else {
                *left -= frames;
            }
        }
        pack::pack(&self.scratch, self.bits, self.format, &mut self.pending)?;
        Ok(true)
    }

    fn finish_dop(&mut self) -> Result<()> {
        if let Mode::Dop(enc) = &mut self.mode {
            self.scratch.clear();
            enc.flush(&mut self.scratch);
            pack::pack(&self.scratch, 24, self.format, &mut self.pending)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsd::testfiles;
    use crate::source::open;

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("vela-engine-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}-feeder-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// 24 bites, 2 csatornás WAV fájl bájtjai.
    fn wav24(rate: u32, samples: &[i32]) -> Vec<u8> {
        let data_len = samples.len() * 3;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * 6).to_le_bytes());
        v.extend_from_slice(&6u16.to_le_bytes());
        v.extend_from_slice(&24u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data_len as u32).to_le_bytes());
        for s in samples {
            v.extend_from_slice(&s.to_le_bytes()[..3]);
        }
        v
    }

    fn noise(n: usize, bits: u32, seed: u64) -> Vec<i32> {
        let mut x = seed;
        let range = 1i64 << bits;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (((x >> 33) as i64 % range) - range / 2) as i32
            })
            .collect()
    }

    fn drain(feeder: &mut Feeder<'_>, period: usize) -> Vec<u8> {
        let mut out = Vec::new();
        while !feeder.finished() {
            feeder.fill(period, &mut out).unwrap();
        }
        out
    }

    #[test]
    fn wav_through_feeder_is_bit_exact_in_every_device_format() {
        let samples = noise(2 * 9_999, 24, 42);
        let path = temp_file("a.wav", &wav24(96_000, &samples));
        for fmt in pack::candidates(24) {
            let mut src = open(&path).unwrap();
            let mut feeder = Feeder::new(src.as_mut(), fmt, None).unwrap();
            assert_eq!(feeder.rate(), 96_000);
            let bytes = drain(&mut feeder, 441);
            let got = pack::unpack(&bytes, 24, fmt);
            // a vége csenddel kiegészítve az utolsó periódusig
            assert_eq!(&got[..samples.len()], &samples[..], "{fmt:?}");
            assert!(got[samples.len()..].iter().all(|&s| s == 0));
        }
    }

    #[test]
    fn dsf_through_feeder_gives_dop() {
        let left: Vec<u8> = (0..4096u32 * 2).map(|i| (i * 7) as u8).collect();
        let right: Vec<u8> = (0..4096u32 * 2).map(|i| (i * 13 + 5) as u8).collect();
        let path = temp_file("b.dsf", &testfiles::dsf(2_822_400, &[left.clone(), right.clone()], 4096));
        let mut src = open(&path).unwrap();
        let fmt = DeviceFormat::new(32, 24);
        let mut feeder = Feeder::new(src.as_mut(), fmt, None).unwrap();
        assert_eq!(feeder.rate(), 176_400);
        assert_eq!(feeder.transport(), Transport::Dop);
        let bytes = drain(&mut feeder, 1000);
        // Minden minta 4 bájt: [0, új, régi, jelölő]
        let (frames, _) = bytes.as_chunks::<8>();
        for (i, f) in frames.iter().take(left.len() / 2).enumerate() {
            let marker = if i % 2 == 0 { 0x05 } else { 0xFA };
            assert_eq!(f[..4], [0, left[2 * i + 1], left[2 * i], marker], "bal, {i}. keret");
            assert_eq!(f[4..], [0, right[2 * i + 1], right[2 * i], marker], "jobb, {i}. keret");
        }
        // A kitöltő csend is szabályos DoP (a jelölők tovább váltakoznak)
        let tail = frames[left.len() / 2];
        assert_eq!(tail[1..3], [0x69, 0x69]);
    }

    #[test]
    fn max_secs_limits_output() {
        let samples = noise(2 * 96_000, 24, 7);
        let path = temp_file("c.wav", &wav24(96_000, &samples));
        let mut src = open(&path).unwrap();
        let mut feeder = Feeder::new(src.as_mut(), DeviceFormat::new(24, 24), Some(0.25)).unwrap();
        let mut out = Vec::new();
        let mut real = 0;
        while !feeder.finished() {
            real += feeder.fill(1000, &mut out).unwrap();
        }
        assert_eq!(real, 24_000);
    }

    #[test]
    fn lossy_format_is_refused() {
        let path = temp_file("d.wav", &wav24(48_000, &noise(20, 24, 1)));
        let mut src = open(&path).unwrap();
        assert!(Feeder::new(src.as_mut(), DeviceFormat::new(16, 16), None).is_err());
    }
}
