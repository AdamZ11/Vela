//! MQA felismerése. A kibontás (dekódolás) licencköteles, ezt a Vela nem végzi: a felismert
//! fájlt változatlanul (bit-perfect) adja tovább, és az MQA-képes DAC bontja ki.
//!
//! Két jel alapján:
//! - **Címke:** az MQA-kódoló a FLAC Vorbis-megjegyzéseibe írja magát (`MQAENCODER`, esetleg
//!   az `ENCODER` mezőbe), az eredeti mintavételt pedig az `ORIGINALSAMPLERATE` mezőbe.
//! - **A jel:** az MQA a minták alsó bitjeibe rejti az adatait. A két csatorna kizáró vagyából
//!   (L XOR R) egy bithelyen kiolvasott bitfolyamban rendszeresen megjelenik egy 36 bites
//!   szinkronszó. Ha ugyanazon a bithelyen legalább kétszer előkerül, a fájl MQA (véletlenül
//!   egy 36 bites minta kétszer ugyanott gyakorlatilag nem fordul elő).

use std::path::Path;

use crate::format::SampleKind;
use crate::source::{AudioSource, Chunk};

/// Az MQA szinkronszava (36 bit).
pub const SYNC: u64 = 0xB_E049_8C88;
const SYNC_MASK: u64 = (1 << 36) - 1;
/// Ennyi találat kell ugyanazon a bithelyen.
const HITS: u8 = 2;

/// Egy MQA-fájl adatai.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mqa {
    /// Az eredeti (stúdió) mintavétel Hz-ben, ha a címke megadja (pl. 192 000).
    pub original_rate: Option<u32>,
}

/// MQA-címkék a FLAC fájlban. `None`, ha nincs ilyen címke, vagy a fájl nem FLAC.
pub fn from_tags(path: &Path) -> Option<Mqa> {
    let vc = crate::meta::flac_comments(path)?;
    let encoder = vc.get("MQAENCODER").is_some() || vc.get_all("ENCODER").any(|e| e.to_ascii_uppercase().contains("MQA"));
    let original_rate = vc.get("ORIGINALSAMPLERATE").and_then(|s| s.trim().parse::<u32>().ok()).filter(|r| *r >= 8_000);
    (encoder || (original_rate.is_some() && vc.get("MQASTUDIO").is_some())).then_some(Mqa { original_rate })
}

/// Érdemes-e a jelben keresni: kétcsatornás, 16 vagy 24 bites PCM, 44,1 / 48 kHz vagy ezek
/// kétszerese (az MQA-fájlok ilyenek).
pub fn may_contain(info: &crate::format::StreamInfo) -> bool {
    matches!(info.kind, SampleKind::Pcm { bits: 16 | 24 })
        && info.channels == 2
        && matches!(info.sample_rate, 44_100 | 48_000 | 88_200 | 96_000)
}

/// A szinkronszó keresése egy összefésült kétcsatornás PCM-folyamban.
#[derive(Debug, Clone)]
pub struct Detector {
    bits: u32,
    buf: [u64; 32],
    hits: [u8; 32],
}

impl Detector {
    pub fn new(bits: u32) -> Self {
        Self { bits: bits.min(32), buf: [0; 32], hits: [0; 32] }
    }

    /// Újabb minták (L, R, L, R, …). `true`, ha a fájl MQA.
    pub fn feed(&mut self, samples: &[i32]) -> bool {
        for [l, r] in samples.as_chunks::<2>().0 {
            let x = (l ^ r) as u32;
            for p in 0..self.bits as usize {
                let b = &mut self.buf[p];
                *b = (*b << 1) | u64::from((x >> p) & 1);
                if *b & SYNC_MASK == SYNC {
                    self.hits[p] += 1;
                    if self.hits[p] >= HITS {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// A forrás első `max_secs` másodpercének átvizsgálása. A forrást az elejéről olvassa.
pub fn detect(source: &mut dyn AudioSource, max_secs: f64) -> bool {
    let info = source.info().clone();
    if !may_contain(&info) {
        return false;
    }
    let SampleKind::Pcm { bits } = info.kind else { return false };
    let mut detector = Detector::new(bits);
    let limit = (max_secs * f64::from(info.sample_rate)) as u64 * 2;
    let mut seen = 0u64;
    while seen < limit {
        match source.next_chunk() {
            Ok(Some(Chunk::Pcm(s))) => {
                seen += s.len() as u64;
                if detector.feed(s) {
                    return true;
                }
            }
            Ok(Some(Chunk::Dsd(_))) | Ok(None) | Err(_) => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Álzaj (determinisztikus), hogy a teszt ne függjön véletlentől.
    fn noise(n: usize, seed: u32) -> Vec<i32> {
        let mut x = seed.wrapping_mul(2_654_435_761).max(1);
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x as i32) >> 8
            })
            .collect()
    }

    /// A szinkronszó beírása a `pos`. bithelyre (L XOR R), a `at`. kerettől.
    fn embed(s: &mut [i32], pos: u32, at: usize) {
        for i in 0..36 {
            let want = ((SYNC >> (35 - i)) & 1) as i32;
            let f = (at + i) * 2;
            let have = ((s[f] ^ s[f + 1]) >> pos) & 1;
            if have != want {
                s[f + 1] ^= 1 << pos;
            }
        }
    }

    #[test]
    fn finds_the_sync_word_repeated_at_one_bit_position() {
        let mut s = noise(2 * 48_000, 7);
        embed(&mut s, 3, 1_000);
        embed(&mut s, 3, 20_000);
        assert!(Detector::new(24).feed(&s));
    }

    #[test]
    fn a_single_occurrence_or_plain_noise_is_not_mqa() {
        let mut s = noise(2 * 48_000, 8);
        assert!(!Detector::new(24).feed(&s));
        embed(&mut s, 5, 3_000);
        assert!(!Detector::new(24).feed(&s), "egyetlen találat lehet véletlen");
        // Két találat, de különböző bithelyen: ez sem MQA.
        embed(&mut s, 9, 30_000);
        assert!(!Detector::new(24).feed(&s));
    }

    /// Egy minimális FLAC fájl (csak fejlécek) a megadott Vorbis-megjegyzésekkel.
    fn flac_with(comments: &[&str]) -> std::path::PathBuf {
        let mut b = b"fLaC".to_vec();
        b.extend([0x00, 0x00, 0x00, 34]);
        let mut info = vec![0x10, 0x00, 0x10, 0x00, 0, 0, 0, 0, 0, 0];
        // 48 kHz, 2 csatorna, 24 bit, 0 minta.
        let packed: u64 = (48_000u64 << 44) | (1u64 << 41) | (23u64 << 36);
        info.extend(packed.to_be_bytes());
        info.extend([0u8; 16]);
        b.extend(info);
        let mut vc = Vec::new();
        vc.extend(4u32.to_le_bytes());
        vc.extend(b"vela");
        vc.extend((comments.len() as u32).to_le_bytes());
        for c in comments {
            vc.extend((c.len() as u32).to_le_bytes());
            vc.extend(c.as_bytes());
        }
        b.push(0x84);
        b.extend(&(vc.len() as u32).to_be_bytes()[1..]);
        b.extend(vc);
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::output::feeder::tests::temp_file(&format!("mqa-{n}.flac"), &b)
    }

    #[test]
    fn reads_mqa_tags() {
        let mqa = flac_with(&["TITLE=Partvonal", "MQAENCODER=MQAEncode v1.1", "ORIGINALSAMPLERATE=192000"]);
        assert_eq!(from_tags(&mqa), Some(Mqa { original_rate: Some(192_000) }));
        let plain = flac_with(&["TITLE=Partvonal", "ENCODER=reference libFLAC 1.4.3"]);
        assert_eq!(from_tags(&plain), None);
        let by_encoder = flac_with(&["ENCODER=MQAEncode v1.1, 2.4.0", "X=1", "Y=2", "Z=3"]);
        assert_eq!(from_tags(&by_encoder), Some(Mqa { original_rate: None }));
    }

    #[test]
    fn reads_explicit_from_flac_comments() {
        let explicit = flac_with(&["TITLE=Só és szél", "ITUNESADVISORY=1"]);
        assert!(crate::meta::read_embedded(&explicit).unwrap().explicit);
        let clean = flac_with(&["TITLE=Só és szél", "ITUNESADVISORY=2", "X=1"]);
        assert!(!crate::meta::read_embedded(&clean).unwrap().explicit);
    }

    #[test]
    fn found_across_chunk_boundaries() {
        let mut s = noise(2 * 48_000, 9);
        embed(&mut s, 0, 100);
        embed(&mut s, 0, 40_000);
        let mut d = Detector::new(16);
        let found = s.chunks(2 * 17).any(|c| d.feed(c));
        assert!(found);
    }
}
