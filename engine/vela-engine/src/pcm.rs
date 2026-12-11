//! PCM dekódolás a Symphoniával (FLAC, ALAC, WAV, AIFF, MKA).
//!
//! **Bit-pontosság:** a Symphonia a mintákat a tárolótípus teljes skálájára tolja (pl. a
//! 24 bites FLAC mintát 8 bittel balra, `i32`-be). Ezt itt visszatoljuk, így a
//! [`Chunk::Pcm`] pontosan a fájlban tárolt egész értékeket adja. A helyességet a FLAC
//! fájlokba ágyazott MD5 ellenőrzi ([`crate::verify`]).
//!
//! **Hézagmentesség:** egyes kodekek (pl. ALAC/AAC az M4A-ban) a dekódolt csomag elején és
//! végén plusz kereteket adnak (kódolói késleltetés és kitöltés). A tároló ezt jelzi
//! (`trim_start` / `trim_end`), és mi levágjuk, így a szám pontosan az eredeti hosszú.
//!
//! **Fájl végi címkék:** egyes FLAC fájlok végén régi ID3v1 vagy APE címke van. A Symphonia
//! ezt az utolsó FLAC-kerethez számolná, a keret ellenőrzőösszege elbukna, és az utolsó
//! keret (néhány tized másodperc) elveszne. Ezért a FLAC-ot a címkék nélkül adjuk át neki.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions, VerificationCheck};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{TimeBase, Timestamp};

use crate::format::{SampleKind, StreamInfo};
use crate::input::{ByteSource, Container, FileBytes};
use crate::source::{AudioSource, Chunk};
use crate::{Error, Result};

pub struct PcmSource {
    reader: Box<dyn FormatReader + 'static>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    info: StreamInfo,
    expected_md5: Option<[u8; 16]>,
    buf: Vec<i32>,
    /// Időbélyeg-egység (FLAC/WAV: 1/mintavétel; MKA/M4A-nál eltérhet).
    time_base: TimeBase,
    start_ts: i64,
    /// Tekerés után: az első kiadandó keret; az előtte lévőket a dekódolt csomagból eldobjuk.
    seek_target: Option<u64>,
    at_end: bool,
}

impl PcmSource {
    pub fn open(path: &Path) -> Result<Self> {
        let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
        let mut bytes = FileBytes::open(path)?;
        let head = crate::input::read_head(&mut bytes, 64).map_err(|e| Error::io(path, e))?;
        let container = match Container::sniff(&head) {
            Container::Other => ext.as_deref().map_or(Container::Other, Container::from_extension),
            c => c,
        };
        Self::open_bytes(Box::new(bytes), container, ext.as_deref(), &path.display().to_string())
    }

    /// Megnyitás tetszőleges bájtforrásból. `container`: a felismert tároló (a FLAC végén lévő
    /// címkék levágásához és a felirathoz), `ext`: kiterjesztés-tipp a felismeréshez, `name`:
    /// a hibaüzenetekhez.
    pub fn open_bytes(mut bytes: Box<dyn ByteSource>, container: Container, ext: Option<&str>, name: &str) -> Result<Self> {
        let source: Box<dyn MediaSource> = if container == Container::Flac {
            let len = audio_len_without_trailing_tags(bytes.as_mut()).map_err(|e| Error::Network(format!("{name}: {e}")))?;
            Box::new(Bounded { inner: bytes, len, pos: 0 })
        } else {
            let len = bytes.len();
            Box::new(Bounded { inner: bytes, len, pos: 0 })
        };
        let mss = MediaSourceStream::new(source, MediaSourceStreamOptions::default());

        let mut hint = Hint::new();
        match (ext, container) {
            (Some(ext), _) => {
                hint.with_extension(ext);
            }
            (None, Container::Flac) => {
                hint.with_extension("flac");
            }
            (None, Container::Wav) => {
                hint.with_extension("wav");
            }
            (None, Container::Aiff) => {
                hint.with_extension("aiff");
            }
            _ => {}
        }

        let reader = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| Error::Unsupported(format!("{name}: {e}")))?;

        let track = reader
            .default_track(TrackType::Audio)
            .ok_or_else(|| Error::Unsupported("nincs hangsáv a fájlban".into()))?;
        let track_id = track.id;
        let total_frames = track.num_frames;
        let track_time_base = track.time_base;
        let start_ts = track.start_ts.get();
        let params = match &track.codec_params {
            Some(CodecParameters::Audio(p)) => p.clone(),
            _ => return Err(Error::Unsupported("nincs hang-kodek paraméter".into())),
        };

        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(|e| Error::Unsupported(format!("kodek: {e}")))?;

        let sample_rate = params
            .sample_rate
            .ok_or_else(|| Error::Malformed("ismeretlen mintavétel".into()))?;
        let channels = params
            .channels
            .as_ref()
            .map(|c| c.count())
            .ok_or_else(|| Error::Malformed("ismeretlen csatornaszám".into()))?;
        // Az ALAC bitmélysége csak a kodek konfigurációjában („magic cookie”) van meg.
        let bits = params
            .bits_per_sample
            .or_else(|| params.extra_data.as_deref().and_then(alac_bit_depth))
            .ok_or_else(|| Error::Unsupported("ismeretlen bitmélység (lebegőpontos vagy veszteséges forrás?)".into()))?;
        if !(8..=32).contains(&bits) {
            return Err(Error::Unsupported(format!("{bits} bites minták")));
        }
        let time_base = track_time_base
            .or_else(|| TimeBase::try_from_recip(sample_rate))
            .ok_or_else(|| Error::Malformed("ismeretlen időalap".into()))?;

        let expected_md5 = match params.verification_check {
            Some(VerificationCheck::Md5(md5)) if md5 != [0; 16] => Some(md5),
            _ => None,
        };

        // Tömörítetlen PCM-nél a felületen a tároló neve az érdekes (WAV, AIFF), nem a kodeké.
        let mut codec = decoder.codec_info().short_name.to_string();
        if codec.starts_with("pcm_") {
            codec = match container {
                Container::Wav => "wav",
                Container::Aiff => "aiff",
                _ => "pcm",
            }
            .into();
        }
        Ok(Self {
            reader,
            decoder,
            track_id,
            info: StreamInfo {
                sample_rate,
                channels: u16::try_from(channels).map_err(|_| Error::Unsupported("túl sok csatorna".into()))?,
                kind: SampleKind::Pcm { bits },
                total_frames,
                codec,
            },
            expected_md5,
            buf: Vec::new(),
            time_base,
            start_ts,
            seek_target: None,
            at_end: false,
        })
    }

    /// Időbélyeg → keret (a szám elejétől).
    fn ts_to_frame(&self, ts: i64) -> u64 {
        let rel = (ts - self.start_ts).max(0) as u128;
        let tb = &self.time_base;
        (rel * u128::from(tb.numer.get()) * u128::from(self.info.sample_rate) / u128::from(tb.denom.get())) as u64
    }

    /// Keret → időbélyeg.
    fn frame_to_ts(&self, frame: u64) -> i64 {
        let tb = &self.time_base;
        let rel = u128::from(frame) * u128::from(tb.denom.get())
            / (u128::from(tb.numer.get()) * u128::from(self.info.sample_rate));
        self.start_ts + rel as i64
    }

    /// A fájlba ágyazott MD5 (FLAC STREAMINFO), ha van és nem nulla.
    pub fn expected_md5(&self) -> Option<[u8; 16]> {
        self.expected_md5
    }

    fn bits(&self) -> u32 {
        match self.info.kind {
            SampleKind::Pcm { bits } => bits,
            SampleKind::Dsd { .. } => unreachable!("a PcmSource mindig PCM"),
        }
    }
}

impl AudioSource for PcmSource {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn next_chunk(&mut self) -> Result<Option<Chunk<'_>>> {
        let shift = 32 - self.bits();
        let ch = usize::from(self.info.channels);
        if self.at_end {
            return Ok(None);
        }
        loop {
            let packet = match self.reader.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Ok(None),
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(None);
                }
                Err(e) => return Err(Error::Decode(e.to_string())),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let packet_frame = self.ts_to_frame(packet.pts.get());
            let decoded = self
                .decoder
                .decode(&packet)
                .map_err(|e| Error::Decode(e.to_string()))?;
            if matches!(decoded, GenericAudioBufferRef::F32(_) | GenericAudioBufferRef::F64(_)) {
                return Err(Error::Unsupported("lebegőpontos PCM".into()));
            }
            let frames = decoded.frames();
            if frames == 0 {
                continue;
            }
            // A csomag eleje/vége, ami nem tartozik a hanghoz (kódolói késleltetés, kitöltés).
            let mut begin = (packet.trim_start.get() as usize).min(frames);
            let end = frames.saturating_sub(packet.trim_end.get() as usize);
            // Tekerés után: a cél előtti keretek eldobása.
            if let Some(target) = self.seek_target {
                let skip = target.saturating_sub(packet_frame) as usize;
                if begin + skip >= end {
                    continue;
                }
                begin += skip;
                self.seek_target = None;
            }
            if begin >= end {
                continue;
            }
            // Teljes skálájú i32-be másolás (a Symphonia konverziója balra tol), majd vissza
            // a forrás bitmélységére. Aritmetikai eltolás: az előjel megmarad.
            decoded.copy_to_vec_interleaved::<i32>(&mut self.buf);
            let out = &mut self.buf[begin * ch..end * ch];
            if shift > 0 {
                for s in out.iter_mut() {
                    *s >>= shift;
                }
            }
            return Ok(Some(Chunk::Pcm(&self.buf[begin * ch..end * ch])));
        }
    }

    fn seek(&mut self, frame: u64) -> Result<u64> {
        if let Some(total) = self.info.total_frames
            && frame >= total
        {
            self.at_end = true;
            return Ok(total);
        }
        self.at_end = false;
        let ts = Timestamp::new(self.frame_to_ts(frame));
        self.reader
            .seek(SeekMode::Accurate, SeekTo::Timestamp { ts, track_id: self.track_id })
            .map_err(|e| Error::Decode(format!("tekerés: {e}")))?;
        self.decoder.reset();
        self.seek_target = Some(frame);
        Ok(frame)
    }
}

/// A fájl hossza a végén lévő ID3v1 („TAG”, 128 bájt) és APEv2 („APETAGEX”) címkék nélkül.
fn audio_len_without_trailing_tags(file: &mut dyn ByteSource) -> std::io::Result<u64> {
    let mut len = file.len();
    loop {
        if len >= 128 {
            let mut id = [0u8; 3];
            file.seek(SeekFrom::Start(len - 128))?;
            file.read_exact(&mut id)?;
            if &id == b"TAG" {
                len -= 128;
                continue;
            }
        }
        if len >= 32 {
            let mut footer = [0u8; 32];
            file.seek(SeekFrom::Start(len - 32))?;
            file.read_exact(&mut footer)?;
            if &footer[..8] == b"APETAGEX" {
                // A méret a láblécet tartalmazza, a fejlécet (ha van, 32 bájt) nem.
                let size = u64::from(u32::from_le_bytes([footer[12], footer[13], footer[14], footer[15]]));
                let flags = u32::from_le_bytes([footer[20], footer[21], footer[22], footer[23]]);
                let header = if flags & (1 << 31) != 0 { 32 } else { 0 };
                if size + header <= len {
                    len -= size + header;
                    continue;
                }
            }
        }
        break;
    }
    file.seek(SeekFrom::Start(0))?;
    Ok(len)
}

/// Egy bájtforrás első `len` bájtja, kereshető forrásként.
struct Bounded {
    inner: Box<dyn ByteSource>,
    len: u64,
    pos: u64,
}

impl Read for Bounded {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.len.saturating_sub(self.pos);
        let n = (buf.len() as u64).min(left) as usize;
        if n == 0 {
            return Ok(0);
        }
        let got = self.inner.read(&mut buf[..n])?;
        self.pos += got as u64;
        Ok(got)
    }
}

impl Seek for Bounded {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => p as i128,
            SeekFrom::End(d) => self.len as i128 + d as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
        };
        if target < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "negatív pozíció"));
        }
        let target = target as u64;
        self.inner.seek(SeekFrom::Start(target))?;
        self.pos = target;
        Ok(target)
    }
}

impl MediaSource for Bounded {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

/// Az ALAC bitmélysége a kodek konfigurációjából (ALACSpecificConfig, 24 bájt, előtte
/// esetleg „frma” és „alac” atomfejléc).
fn alac_bit_depth(extra: &[u8]) -> Option<u32> {
    let mut buf = extra;
    if buf.len() >= 12 && &buf[4..8] == b"frma" {
        buf = &buf[12..];
    }
    if buf.len() >= 12 && &buf[4..8] == b"alac" {
        buf = &buf[12..];
    }
    if buf.len() != 24 && buf.len() != 48 {
        return None;
    }
    match u32::from(buf[5]) {
        b @ 8..=32 => Some(b),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailing_tags_are_hidden() {
        let dir = std::env::temp_dir().join("vela-engine-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}-tags.bin", std::process::id()));
        let audio = vec![0xAAu8; 1000];
        let mut bytes = audio.clone();
        // APEv2 fejléccel és lábléccel (32 + 10 + 32), utána ID3v1
        let mut ape_footer = Vec::new();
        ape_footer.extend_from_slice(b"APETAGEX");
        ape_footer.extend_from_slice(&2000u32.to_le_bytes());
        ape_footer.extend_from_slice(&42u32.to_le_bytes()); // 10 bájt tétel + 32 bájt lábléc
        ape_footer.extend_from_slice(&1u32.to_le_bytes());
        ape_footer.extend_from_slice(&(1u32 << 31).to_le_bytes());
        ape_footer.extend_from_slice(&[0; 8]);
        bytes.extend_from_slice(&ape_footer); // fejléc (ugyanaz a forma)
        bytes.extend_from_slice(&[1; 10]);
        bytes.extend_from_slice(&ape_footer);
        let mut id3 = vec![0u8; 128];
        id3[..3].copy_from_slice(b"TAG");
        bytes.extend_from_slice(&id3);
        std::fs::write(&path, &bytes).unwrap();

        let mut f = FileBytes::open(&path).unwrap();
        assert_eq!(audio_len_without_trailing_tags(&mut f).unwrap(), 1000);
        let mut b = Bounded { inner: Box::new(f), len: 1000, pos: 0 };
        let mut all = Vec::new();
        b.read_to_end(&mut all).unwrap();
        assert_eq!(all, audio);
        assert_eq!(b.seek(SeekFrom::End(-10)).unwrap(), 990);
    }

    #[test]
    fn alac_cookie_bit_depth() {
        let mut cfg = vec![0u8; 24];
        cfg[5] = 24;
        assert_eq!(alac_bit_depth(&cfg), Some(24));
        let mut wrapped = vec![0, 0, 0, 12, b'f', b'r', b'm', b'a', b'a', b'l', b'a', b'c'];
        wrapped.extend_from_slice(&[0, 0, 0, 36, b'a', b'l', b'a', b'c', 0, 0, 0, 0]);
        wrapped.extend_from_slice(&cfg);
        assert_eq!(alac_bit_depth(&wrapped), Some(24));
        assert_eq!(alac_bit_depth(&[0; 10]), None);
    }
}
