//! Egy szám mintáinak előállítása a kimeneti eszköz bájtformátumában.
//!
//! Platformfüggetlen, ezért végponttól végpontig tesztelhető: amit ez ad, az megy változatlanul
//! a hangkártya pufferébe. A szám végén **nem** tölt ki csenddel (azt a lejátszó dönti el), így
//! a következő szám hézag nélkül folytathatja.

use super::{Carrier, OpenFormat, StreamSpec};
use crate::bitperfect::Transport;
use crate::dop::DopEncoder;
use crate::pack::{self, DeviceFormat};
use crate::source::{AudioSource, Chunk};
use crate::{Error, Result, StreamInfo};

enum Mode {
    Pcm,
    Dop(DopEncoder),
    /// A DSD bájtok változatlanul (natív DSD kimenet).
    Native,
}

pub struct Feeder {
    source: Box<dyn AudioSource>,
    format: DeviceFormat,
    mode: Mode,
    spec: StreamSpec,
    pending: Vec<u8>,
    pos: usize,
    scratch: Vec<i32>,
    eof: bool,
    frames_left: Option<u64>,
    /// A szám elejétől kiadott keretek (a kimenet mintavételén).
    position: u64,
    /// Keretek másodpercenként a kimeneten (natív DSD-nél a DSD ráta nyolcada).
    rate: u32,
    /// A bitmélység-csökkentés ditherének véletlenszám-állapota.
    dither: u32,
    /// Lekeverés a kimenet ennyi csatornájára (a forrásnál kevesebb), lásd
    /// [`OpenFormat::downmix_from`].
    downmix: Option<usize>,
}

impl Feeder {
    /// `max_secs`: legfeljebb ennyi másodperc a forrásból (teszteléshez), `None` = mind.
    pub fn new(source: Box<dyn AudioSource>, format: DeviceFormat, max_secs: Option<f64>) -> Result<Self> {
        Self::with_reduce(source, format, max_secs, false)
    }

    /// `reduce`: kisebb bitmélységű kimenetre is mehet, ditherrel (csak megosztott módban,
    /// ahol a lejátszás úgysem bit-perfect).
    fn with_reduce(source: Box<dyn AudioSource>, format: DeviceFormat, max_secs: Option<f64>, reduce: bool) -> Result<Self> {
        let spec = StreamSpec::of(source.info());
        if u32::from(format.valid_bits) < spec.bits && !(reduce && !spec.dop) {
            return Err(Error::FormatNotSupported(format!(
                "{} bites adat nem fér el {} formátumban",
                spec.bits,
                format.label()
            )));
        }
        let mode = if spec.dop { Mode::Dop(DopEncoder::new(usize::from(spec.channels))) } else { Mode::Pcm };
        Ok(Self::build(source, format, mode, spec, spec.rate, max_secs))
    }

    /// Natív DSD kimenethez: a forrás DSD bájtjai változatlanul, csatornánként összefésülve.
    pub fn native(source: Box<dyn AudioSource>, max_secs: Option<f64>) -> Result<Self> {
        let spec = StreamSpec::of(source.info());
        if !spec.dop {
            return Err(Error::FormatNotSupported("natív DSD kimenetre csak DSD forrás mehet".into()));
        }
        Ok(Self::build(source, DeviceFormat::new(8, 8), Mode::Native, spec, spec.rate * 2, max_secs))
    }

    fn build(
        source: Box<dyn AudioSource>,
        format: DeviceFormat,
        mode: Mode,
        spec: StreamSpec,
        rate: u32,
        max_secs: Option<f64>,
    ) -> Self {
        Self {
            source,
            format,
            mode,
            spec,
            pending: Vec::new(),
            pos: 0,
            scratch: Vec::new(),
            eof: false,
            frames_left: max_secs.map(|s| (s * f64::from(rate)).round() as u64),
            position: 0,
            rate,
            dither: 0x9E37_79B9,
            downmix: None,
        }
    }

    /// Megnyitott kimenethez: ellenőrzi, hogy a szám hézag nélkül mehet-e rajta.
    pub fn for_output(source: Box<dyn AudioSource>, out: &OpenFormat) -> Result<Self> {
        let spec = StreamSpec::of(source.info());
        if !out.accepts(&spec) {
            return Err(Error::FormatNotSupported(format!("{spec} nem megy a megnyitott {out} kimeneten")));
        }
        if out.native_dsd {
            return Self::native(source, None);
        }
        if out.downmix_from.is_some() {
            let mut feeder = Self::with_reduce(source, out.format, None, true)?;
            feeder.downmix = Some(usize::from(out.channels));
            return Ok(feeder);
        }
        Self::with_reduce(source, out.format, None, out.shared)
    }

    pub fn info(&self) -> &StreamInfo {
        self.source.info()
    }

    /// A fájl eredeti formátuma (DSD → PCM átalakításnál a DSD).
    pub fn source_info(&self) -> &StreamInfo {
        self.source.original_info()
    }

    pub fn spec(&self) -> StreamSpec {
        self.spec
    }

    /// Keretek másodpercenként a kimeneten (DoP-nál a DSD ráta tizenhatoda, natív DSD-nél a
    /// nyolcada).
    pub fn rate(&self) -> u32 {
        self.rate
    }

    fn carrier(&self) -> Carrier {
        match self.mode {
            Mode::Pcm => Carrier::Pcm,
            Mode::Dop(_) => Carrier::Dop,
            Mode::Native => Carrier::NativeDsd,
        }
    }

    /// A kimenet csatornái (lekeverésnél kevesebb, mint a forrásé).
    pub fn channels(&self) -> usize {
        self.downmix.unwrap_or(usize::from(self.spec.channels))
    }

    pub fn transport(&self) -> Transport {
        match self.mode {
            Mode::Pcm => Transport::Pcm { rate: self.spec.rate, valid_bits: u32::from(self.format.valid_bits) },
            Mode::Dop(_) => Transport::Dop,
            Mode::Native => Transport::NativeDsd,
        }
    }

    pub fn bytes_per_frame(&self) -> usize {
        self.channels() * self.format.bytes_per_sample()
    }

    /// A szám hossza kimeneti keretben, ha ismert.
    pub fn total_frames(&self) -> Option<u64> {
        let total = self.source.info().total_frames?;
        Some(match self.mode {
            Mode::Pcm => total,
            Mode::Dop(_) => total.div_ceil(16),
            Mode::Native => total.div_ceil(8),
        })
    }

    /// A szám elejétől kiadott keretek.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Elfogyott-e a forrás és a puffer.
    pub fn finished(&self) -> bool {
        self.eof && self.pos >= self.pending.len()
    }

    /// Legfeljebb `frames` keretet fűz az `out` végéhez; visszaadja, hányat. Kevesebbet csak a
    /// szám végén ad, `0`-t pedig csak akkor, ha a szám véget ért.
    pub fn read(&mut self, frames: usize, out: &mut Vec<u8>) -> Result<usize> {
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
        let n = written / bpf;
        self.position += n as u64;
        Ok(n)
    }

    /// Pontosan `frames` keretet fűz az `out` végéhez, a szám vége után csenddel.
    /// Visszaadja, hány keret volt valódi hang.
    pub fn fill(&mut self, frames: usize, out: &mut Vec<u8>) -> Result<usize> {
        let real = self.read(frames, out)?;
        if real < frames {
            silence(&self.format, self.carrier(), self.channels(), frames - real, out)?;
        }
        Ok(real)
    }

    /// Ugrás a szám `frame`-edik kimeneti keretére. Visszaadja a tényleges pozíciót
    /// (DSD-nél legfeljebb egy kerettel korábbi).
    pub fn seek(&mut self, frame: u64) -> Result<u64> {
        let actual = match &mut self.mode {
            Mode::Pcm => self.source.seek(frame)?,
            Mode::Dop(enc) => {
                *enc = DopEncoder::new(usize::from(self.spec.channels));
                self.source.seek(frame * 16)? / 16
            }
            Mode::Native => self.source.seek(frame * 8)? / 8,
        };
        self.pending.clear();
        self.pos = 0;
        self.eof = false;
        self.position = actual;
        Ok(actual)
    }

    /// Új adat a forrásból a pufferbe. `false`, ha elfogyott.
    fn refill(&mut self) -> Result<bool> {
        self.pending.clear();
        self.pos = 0;
        let channels = self.channels();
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
                if let Some(out) = self.downmix {
                    let target = u32::from(self.format.valid_bits);
                    pack::downmix(&mut self.scratch, usize::from(self.spec.channels), out, self.spec.bits, target, &mut self.dither);
                    if let Some(left) = &mut self.frames_left {
                        let frames = (self.scratch.len() / out) as u64;
                        if frames >= *left {
                            self.scratch.truncate(*left as usize * out);
                            *left = 0;
                        } else {
                            *left -= frames;
                        }
                    }
                    pack::pack(&self.scratch, target, self.format, &mut self.pending)?;
                    return Ok(true);
                }
            }
            Some(Chunk::Dsd(bytes)) => match &mut self.mode {
                Mode::Dop(enc) => enc.encode(bytes, &mut self.scratch),
                Mode::Native => {
                    let mut bytes = bytes;
                    if let Some(left) = &mut self.frames_left {
                        let frames = (bytes.len() / channels) as u64;
                        if frames >= *left {
                            bytes = &bytes[..*left as usize * channels];
                            *left = 0;
                        } else {
                            *left -= frames;
                        }
                    }
                    self.pending.extend_from_slice(bytes);
                    return Ok(true);
                }
                Mode::Pcm => return Err(Error::Decode("DSD adat PCM forrásból".into())),
            },
        }
        if let Some(left) = &mut self.frames_left {
            let frames = (self.scratch.len() / channels) as u64;
            if frames >= *left {
                self.scratch.truncate(*left as usize * channels);
                *left = 0;
            } else {
                *left -= frames;
            }
        }
        if self.spec.bits > u32::from(self.format.valid_bits) {
            let target = u32::from(self.format.valid_bits);
            pack::reduce(&mut self.scratch, self.spec.bits, target, &mut self.dither);
            pack::pack(&self.scratch, target, self.format, &mut self.pending)?;
        } else {
            pack::pack(&self.scratch, self.spec.bits, self.format, &mut self.pending)?;
        }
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

/// `frames` keret csend az eszköz formátumában: PCM-nél nulla, DSD-nél DSD-csend (a nulla bájt
/// DSD-ben teljes kitérés lenne, ami pattog).
///
/// A DoP-jelölőket itt 0x05-re állítjuk; a kimenet úgyis minden keretre újraírja őket a saját
/// számlálója szerint (lásd [`stamp_dop_markers`]), így a váltakozás számok, tekerés és szünet
/// között sem törik meg.
pub fn silence(format: &DeviceFormat, carrier: Carrier, channels: usize, frames: usize, out: &mut Vec<u8>) -> Result<()> {
    match carrier {
        Carrier::Pcm => {
            out.resize(out.len() + frames * channels * format.bytes_per_sample(), 0);
            return Ok(());
        }
        Carrier::NativeDsd => {
            out.resize(out.len() + frames * channels, crate::dop::DSD_SILENCE);
            return Ok(());
        }
        Carrier::Dop => {}
    }
    let mut sample = Vec::with_capacity(4);
    let s = (0x05 << 16) | (i32::from(crate::dop::DSD_SILENCE) << 8) | i32::from(crate::dop::DSD_SILENCE);
    pack::pack(&[s], 24, *format, &mut sample)?;
    out.reserve(frames * channels * sample.len());
    for _ in 0..frames * channels {
        out.extend_from_slice(&sample);
    }
    Ok(())
}

/// A DoP-jelölők (0x05 / 0xFA) beírása keretenként váltakozva, a `phase` állapotból folytatva.
/// Csak a jelölő bájtot írja; a DSD adathoz nem nyúl.
pub fn stamp_dop_markers(format: &DeviceFormat, channels: usize, bytes: &mut [u8], phase: &mut usize) {
    let w = format.bytes_per_sample();
    // A 24 bites DoP minta felső bájtja; nagyobb tárolóban balra igazítva → a tároló felső bájtja.
    let at = w - 1;
    for frame in bytes.chunks_exact_mut(w * channels) {
        let m = crate::dop::MARKERS[*phase];
        *phase ^= 1;
        for c in 0..channels {
            frame[c * w + at] = m;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::dsd::testfiles;
    use crate::source::open;

    pub(crate) fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("vela-engine-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// `bits` bites (16 vagy 24), 2 csatornás WAV fájl bájtjai.
    pub(crate) fn wav(rate: u32, bits: u16, samples: &[i32]) -> Vec<u8> {
        let width = usize::from(bits / 8);
        let data_len = samples.len() * width;
        let block = 2 * bits / 8;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
        v.extend_from_slice(&block.to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data_len as u32).to_le_bytes());
        for s in samples {
            v.extend_from_slice(&s.to_le_bytes()[..width]);
        }
        v
    }

    /// Többcsatornás WAV (WAVE_FORMAT_EXTENSIBLE, a szokásos csatornamaszkkal, pl. 5.1).
    pub(crate) fn wav_multi(rate: u32, bits: u16, channels: u16, samples: &[i32]) -> Vec<u8> {
        let width = usize::from(bits / 8);
        let data_len = samples.len() * width;
        let block = channels * bits / 8;
        let mask: u32 = match channels {
            6 => 0x3F,
            8 => 0x63F,
            n => (1u32 << n) - 1,
        };
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&((60 + data_len) as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&40u32.to_le_bytes());
        v.extend_from_slice(&0xFFFEu16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
        v.extend_from_slice(&block.to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(&22u16.to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(&mask.to_le_bytes());
        // KSDATAFORMAT_SUBTYPE_PCM
        v.extend_from_slice(&[0x01, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data_len as u32).to_le_bytes());
        for s in samples {
            v.extend_from_slice(&s.to_le_bytes()[..width]);
        }
        v
    }

    pub(crate) fn noise(n: usize, bits: u32, seed: u64) -> Vec<i32> {
        let mut x = seed;
        let range = 1i64 << bits;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (((x >> 33) as i64 % range) - range / 2) as i32
            })
            .collect()
    }

    fn drain(feeder: &mut Feeder, period: usize) -> Vec<u8> {
        let mut out = Vec::new();
        while !feeder.finished() {
            feeder.fill(period, &mut out).unwrap();
        }
        out
    }

    #[test]
    fn wav_through_feeder_is_bit_exact_in_every_device_format() {
        let samples = noise(2 * 9_999, 24, 42);
        let path = temp_file("feeder-a.wav", &wav(96_000, 24, &samples));
        for fmt in pack::candidates(24) {
            let mut feeder = Feeder::new(open(&path).unwrap(), fmt, None).unwrap();
            assert_eq!(feeder.rate(), 96_000);
            let bytes = drain(&mut feeder, 441);
            let got = pack::unpack(&bytes, 24, fmt);
            // a vége csenddel kiegészítve az utolsó periódusig
            assert_eq!(&got[..samples.len()], &samples[..], "{fmt:?}");
            assert!(got[samples.len()..].iter().all(|&s| s == 0));
        }
    }

    #[test]
    fn read_does_not_pad_and_reports_end() {
        let samples = noise(2 * 1000, 16, 3);
        let path = temp_file("feeder-e.wav", &wav(44_100, 16, &samples));
        let fmt = DeviceFormat::new(32, 24);
        let mut feeder = Feeder::new(open(&path).unwrap(), fmt, None).unwrap();
        let mut out = Vec::new();
        assert_eq!(feeder.read(600, &mut out).unwrap(), 600);
        assert_eq!(feeder.read(600, &mut out).unwrap(), 400);
        assert_eq!(feeder.read(600, &mut out).unwrap(), 0);
        assert!(feeder.finished());
        assert_eq!(feeder.position(), 1000);
        assert_eq!(pack::unpack(&out, 16, fmt), samples);
    }

    #[test]
    fn pcm_seek_is_sample_exact() {
        let samples = noise(2 * 50_000, 24, 9);
        let path = temp_file("feeder-f.wav", &wav(48_000, 24, &samples));
        let fmt = DeviceFormat::new(32, 24);
        let mut feeder = Feeder::new(open(&path).unwrap(), fmt, None).unwrap();
        let mut out = Vec::new();
        feeder.read(100, &mut out).unwrap();
        for target in [12_345u64, 0, 49_999, 31_000] {
            assert_eq!(feeder.seek(target).unwrap(), target);
            out.clear();
            let n = feeder.read(500, &mut out).unwrap();
            let t = target as usize;
            let expect = &samples[t * 2..(t + n) * 2];
            assert_eq!(pack::unpack(&out, 24, fmt), expect, "ugrás ide: {target}");
            assert_eq!(feeder.position(), target + n as u64);
        }
        // a végén túl
        assert_eq!(feeder.seek(60_000).unwrap(), 50_000);
        out.clear();
        assert_eq!(feeder.read(10, &mut out).unwrap(), 0);
    }

    #[test]
    fn dsf_through_feeder_gives_dop() {
        let left: Vec<u8> = (0..4096u32 * 2).map(|i| (i * 7) as u8).collect();
        let right: Vec<u8> = (0..4096u32 * 2).map(|i| (i * 13 + 5) as u8).collect();
        let path = temp_file("feeder-b.dsf", &testfiles::dsf(2_822_400, &[left.clone(), right.clone()], 4096));
        let fmt = DeviceFormat::new(32, 24);
        let mut feeder = Feeder::new(open(&path).unwrap(), fmt, None).unwrap();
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
        // A kitöltő csend is szabályos DoP
        let tail = frames[left.len() / 2];
        assert_eq!(tail[1..3], [0x69, 0x69]);
    }

    #[test]
    fn dsd_seek_lands_on_the_right_bytes() {
        let left: Vec<u8> = (0..4096u32 * 3).map(|i| (i * 7 + i / 256) as u8).collect();
        let right: Vec<u8> = (0..4096u32 * 3).map(|i| (i * 13 + 5) as u8).collect();
        for (name, bytes) in [
            ("feeder-g.dsf", testfiles::dsf(2_822_400, &[left.clone(), right.clone()], 4096)),
            ("feeder-g.dff", testfiles::dff(2_822_400, &[left.clone(), right.clone()])),
        ] {
            let path = temp_file(name, &bytes);
            let fmt = DeviceFormat::new(32, 24);
            let mut feeder = Feeder::new(open(&path).unwrap(), fmt, None).unwrap();
            // DoP keret = 2 bájt csatornánként; a 3000. keret a 6000. bájtnál (a 2. blokkban)
            for target in [3000u64, 10, 2047, 2048, 6143] {
                assert_eq!(feeder.seek(target).unwrap(), target, "{name}");
                let mut out = Vec::new();
                feeder.read(4, &mut out).unwrap();
                let (frames, _) = out.as_chunks::<8>();
                for (k, f) in frames.iter().enumerate() {
                    let b = 2 * (target as usize + k);
                    assert_eq!([f[2], f[1]], [left[b], left[b + 1]], "{name}: bal, {target}+{k}");
                    assert_eq!([f[6], f[5]], [right[b], right[b + 1]], "{name}: jobb, {target}+{k}");
                }
            }
        }
    }

    #[test]
    fn native_dsd_passes_bytes_through_and_seeks() {
        let left: Vec<u8> = (0..4096u32 * 2 + 37).map(|i| (i * 7 + i / 256) as u8).collect();
        let right: Vec<u8> = (0..4096u32 * 2 + 37).map(|i| (i * 13 + 5) as u8).collect();
        for (name, bytes) in [
            ("feeder-n.dsf", testfiles::dsf(2_822_400, &[left.clone(), right.clone()], 4096)),
            ("feeder-n.dff", testfiles::dff(2_822_400, &[left.clone(), right.clone()])),
        ] {
            let path = temp_file(name, &bytes);
            let mut feeder = Feeder::native(open(&path).unwrap(), None).unwrap();
            assert_eq!(feeder.rate(), 352_800, "{name}: bájtkeret másodpercenként");
            assert_eq!(feeder.transport(), Transport::NativeDsd);
            assert_eq!(feeder.total_frames(), Some(left.len() as u64), "{name}");
            let out = drain(&mut feeder, 1000);
            let want: Vec<u8> = left.iter().zip(&right).flat_map(|(l, r)| [*l, *r]).collect();
            assert_eq!(out[..want.len()], want, "{name}: bájtra pontosan");
            assert!(out[want.len()..].iter().all(|&b| b == 0x69), "{name}: a periódus vége DSD-csend");

            for target in [3000u64, 0, 4095, 4096, 8228] {
                assert_eq!(feeder.seek(target).unwrap(), target, "{name}");
                let mut got = Vec::new();
                let n = feeder.read(5, &mut got).unwrap();
                let t = target as usize;
                assert_eq!(got, want[2 * t..2 * (t + n)], "{name}: ugrás ide: {target}");
            }
        }
    }

    #[test]
    fn native_dsd_silence_is_idle_pattern() {
        let mut out = Vec::new();
        silence(&DeviceFormat::new(8, 8), Carrier::NativeDsd, 2, 3, &mut out).unwrap();
        assert_eq!(out, [0x69; 6]);
    }

    #[test]
    fn markers_are_restamped_continuously() {
        let fmt = DeviceFormat::new(24, 24);
        let mut bytes = Vec::new();
        silence(&fmt, Carrier::Dop, 2, 3, &mut bytes).unwrap();
        let mut phase = 1;
        stamp_dop_markers(&fmt, 2, &mut bytes, &mut phase);
        let markers: Vec<u8> = bytes.as_chunks::<3>().0.iter().map(|s| s[2]).collect();
        assert_eq!(markers, [0xFA, 0xFA, 0x05, 0x05, 0xFA, 0xFA]);
        assert_eq!(phase, 0);
        assert!(bytes.as_chunks::<3>().0.iter().all(|s| s[..2] == [0x69, 0x69]));
    }

    #[test]
    fn max_secs_limits_output() {
        let samples = noise(2 * 96_000, 24, 7);
        let path = temp_file("feeder-c.wav", &wav(96_000, 24, &samples));
        let mut feeder = Feeder::new(open(&path).unwrap(), DeviceFormat::new(24, 24), Some(0.25)).unwrap();
        let mut out = Vec::new();
        let mut real = 0;
        while !feeder.finished() {
            real += feeder.fill(1000, &mut out).unwrap();
        }
        assert_eq!(real, 24_000);
    }

    #[test]
    fn lossy_format_is_refused() {
        let path = temp_file("feeder-d.wav", &wav(48_000, 24, &noise(20, 24, 1)));
        assert!(Feeder::new(open(&path).unwrap(), DeviceFormat::new(16, 16), None).is_err());
    }
}
