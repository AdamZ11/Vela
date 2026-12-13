//! PCM dekódolás a Symphoniával (FLAC, ALAC, WAV, AIFF, MKA).
//!
//! **Bit-pontosság:** a Symphonia a mintákat a tárolótípus teljes skálájára tolja (pl. a
//! 24 bites FLAC mintát 8 bittel balra, `i32`-be). Ezt itt visszatoljuk, így a
//! [`Chunk::Pcm`] pontosan a fájlban tárolt egész értékeket adja. A helyességet a FLAC
//! fájlokba ágyazott MD5 ellenőrzi ([`crate::verify`]).

use std::fs::File;
use std::path::Path;

use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions, VerificationCheck};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

use crate::format::{SampleKind, StreamInfo};
use crate::source::{AudioSource, Chunk};
use crate::{Error, Result};

pub struct PcmSource {
    reader: Box<dyn FormatReader + 'static>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    info: StreamInfo,
    expected_md5: Option<[u8; 16]>,
    buf: Vec<i32>,
}

impl PcmSource {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(|e| Error::io(path, e))?;
        let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());

        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let reader = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| Error::Unsupported(format!("{}: {e}", path.display())))?;

        let track = reader
            .default_track(TrackType::Audio)
            .ok_or_else(|| Error::Unsupported("nincs hangsáv a fájlban".into()))?;
        let track_id = track.id;
        let total_frames = track.num_frames;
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
        let bits = params
            .bits_per_sample
            .ok_or_else(|| Error::Unsupported("ismeretlen bitmélység (lebegőpontos vagy veszteséges forrás?)".into()))?;
        if !(8..=32).contains(&bits) {
            return Err(Error::Unsupported(format!("{bits} bites minták")));
        }

        let expected_md5 = match params.verification_check {
            Some(VerificationCheck::Md5(md5)) if md5 != [0; 16] => Some(md5),
            _ => None,
        };

        // Tömörítetlen PCM-nél a felületen a tároló neve az érdekes (WAV, AIFF), nem a kodeké.
        let mut codec = decoder.codec_info().short_name.to_string();
        if codec.starts_with("pcm_") {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            codec = match ext.as_str() {
                "wav" | "wave" => "wav",
                "aif" | "aiff" | "aifc" => "aiff",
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
        })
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
            let decoded = self
                .decoder
                .decode(&packet)
                .map_err(|e| Error::Decode(e.to_string()))?;
            if matches!(decoded, GenericAudioBufferRef::F32(_) | GenericAudioBufferRef::F64(_)) {
                return Err(Error::Unsupported("lebegőpontos PCM".into()));
            }
            if decoded.frames() == 0 {
                continue;
            }
            // Teljes skálájú i32-be másolás (a Symphonia konverziója balra tol), majd vissza
            // a forrás bitmélységére. Aritmetikai eltolás: az előjel megmarad.
            decoded.copy_to_vec_interleaved::<i32>(&mut self.buf);
            if shift > 0 {
                for s in &mut self.buf {
                    *s >>= shift;
                }
            }
            return Ok(Some(Chunk::Pcm(&self.buf)));
        }
    }
}
