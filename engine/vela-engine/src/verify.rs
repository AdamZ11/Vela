//! Dekódolás ellenőrzése.
//!
//! A FLAC fájlok fejlécében ott van a kódolatlan hang MD5 lenyomata: a minták csatornánként
//! összefésülve, előjelesen, kis-endian sorrendben, mintánként ⌈bitmélység / 8⌉ bájton.
//! Ha a dekódolt mintákból számolt MD5 ezzel egyezik, a dekódolás **bit-pontos**.

use std::path::Path;

use md5::{Digest, Md5};

use crate::format::SampleKind;
use crate::pcm::PcmSource;
use crate::source::{AudioSource, Chunk};
use crate::{Error, Result, dsd};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    /// Kiolvasott keretek (PCM: minták csatornánként, DSD: bitek csatornánként).
    pub frames: u64,
    /// A fejlécben megadott keretszám, ha volt.
    pub expected_frames: Option<u64>,
    /// A dekódolt adat MD5-je.
    pub md5: [u8; 16],
    /// A fájlba ágyazott MD5, ha van.
    pub expected_md5: Option<[u8; 16]>,
}

impl VerifyReport {
    /// `Some(true)`: egyezik a beágyazott MD5-tel; `None`: nincs mihez hasonlítani.
    pub fn md5_ok(&self) -> Option<bool> {
        self.expected_md5.map(|e| e == self.md5)
    }

    pub fn frames_ok(&self) -> Option<bool> {
        self.expected_frames.map(|e| e == self.frames)
    }
}

/// A teljes fájl dekódolása és ellenőrzése.
pub fn verify_file(path: &Path) -> Result<VerifyReport> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "dsf" => verify_source(&mut dsd::DsdSource::open_dsf(path)?, None),
        "dff" => verify_source(&mut dsd::DsdSource::open_dff(path)?, None),
        _ => {
            let mut src = PcmSource::open(path)?;
            let expected = src.expected_md5();
            verify_source(&mut src, expected)
        }
    }
}

/// Egy forrás végigolvasása, MD5 és keretszám számolása.
pub fn verify_source(src: &mut dyn AudioSource, expected_md5: Option<[u8; 16]>) -> Result<VerifyReport> {
    let info = src.info().clone();
    let channels = u64::from(info.channels);
    let mut hasher = Md5::new();
    let mut samples: u64 = 0;
    let mut dsd_bytes: u64 = 0;

    let width = match info.kind {
        SampleKind::Pcm { bits } => bits.div_ceil(8) as usize,
        SampleKind::Dsd { .. } => 1,
    };

    while let Some(chunk) = src.next_chunk()? {
        match chunk {
            Chunk::Pcm(data) => {
                samples += data.len() as u64;
                let mut bytes = Vec::with_capacity(data.len() * width);
                for s in data {
                    bytes.extend_from_slice(&s.to_le_bytes()[..width]);
                }
                hasher.update(&bytes);
            }
            Chunk::Dsd(data) => {
                dsd_bytes += data.len() as u64;
                hasher.update(data);
            }
        }
    }

    let frames = match info.kind {
        SampleKind::Pcm { .. } => {
            if !samples.is_multiple_of(channels) {
                return Err(Error::Malformed("a minták száma nem osztható a csatornaszámmal".into()));
            }
            samples / channels
        }
        SampleKind::Dsd { .. } => dsd_bytes * 8 / channels,
    };

    // DSD-nél a fejléc bitre pontos hosszt ad, mi bájtra kerekítve olvasunk.
    let expected_frames = match info.kind {
        SampleKind::Dsd { .. } => info.total_frames.map(|f| f.div_ceil(8) * 8),
        SampleKind::Pcm { .. } => info.total_frames,
    };

    Ok(VerifyReport {
        frames,
        expected_frames,
        md5: hasher.finalize().into(),
        expected_md5,
    })
}

/// MD5 hexadecimálisan.
pub fn hex(md5: &[u8; 16]) -> String {
    md5.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::open;
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;

    fn noise(n: usize, bits: u32, seed: u64) -> Vec<i32> {
        let mut x = seed;
        let range = 1i64 << bits;
        (0..n)
            .map(|i| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                // zaj + lassú szinusz-szerű komponens, hogy a kódoló prediktora is dolgozzon
                let tone = ((i as f64 / 37.0).sin() * (range as f64 / 4.0)) as i64;
                let n = ((x >> 33) as i64 % (range / 8)) - range / 16;
                (tone + n).clamp(-(range / 2), range / 2 - 1) as i32
            })
            .collect()
    }

    fn encode_flac(samples: &[i32], channels: usize, bits: usize, rate: usize) -> Vec<u8> {
        let config = flacenc::config::Encoder::default().into_verified().expect("konfiguráció");
        let source = flacenc::source::MemSource::from_samples(samples, channels, bits, rate);
        let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size).expect("kódolás");
        let mut sink = flacenc::bitsink::ByteSink::new();
        stream.write(&mut sink).expect("írás");
        sink.as_slice().to_vec()
    }

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("vela-engine-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}-verify-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn decode_all(path: &Path) -> Vec<i32> {
        let mut src = open(path).unwrap();
        let mut all = Vec::new();
        while let Some(Chunk::Pcm(s)) = src.next_chunk().unwrap() {
            all.extend_from_slice(s);
        }
        all
    }

    #[test]
    fn flac_decoding_is_bit_exact_16_and_24_bit() {
        // A mintaszám a blokkméret (4096) többszöröse: a flacenc a rövidebb utolsó blokkot a
        // STREAMINFO minimális blokkméretébe is beírja (a libFLAC nem), amitől a Symphonia
        // változó blokkméretűnek hiszi a folyamot, és nem talál érvényes keretet.
        const FRAMES: usize = 5 * 4096;
        for (bits, rate) in [(16usize, 44_100usize), (24, 96_000)] {
            let samples = noise(2 * FRAMES, bits as u32, bits as u64);
            let path = temp_file(&format!("{bits}.flac"), &encode_flac(&samples, 2, bits, rate));

            // 1) a dekódolt minták pontosan az eredetiek
            assert_eq!(decode_all(&path), samples, "{bits} bit");

            // 2) a fájlba ágyazott MD5 egyezik a dekódoltból számolttal
            let report = verify_file(&path).unwrap();
            assert_eq!(report.frames, FRAMES as u64);
            assert_eq!(report.frames_ok(), Some(true));
            assert!(report.expected_md5.is_some(), "a flacenc MD5-öt ír a fejlécbe");
            assert_eq!(report.md5_ok(), Some(true), "{bits} bit: {}", hex(&report.md5));

            // 3) a forrás adatai
            let src = open(&path).unwrap();
            assert_eq!(src.info().kind, crate::SampleKind::Pcm { bits: bits as u32 });
            assert_eq!(src.info().sample_rate, rate as u32);
        }
    }

    #[test]
    fn dsd_report_counts_frames() {
        let data = vec![vec![0x69u8; 5000], vec![0x96u8; 5000]];
        let path = temp_file("x.dsf", &crate::dsd::testfiles::dsf(2_822_400, &data, 4096));
        let report = verify_file(&path).unwrap();
        assert_eq!(report.frames, 40_000);
        assert_eq!(report.frames_ok(), Some(true));
        assert_eq!(report.md5_ok(), None);
    }
}
