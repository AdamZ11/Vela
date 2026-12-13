//! DoP (DSD over PCM, 1.1-es szabvány): DSD szállítása PCM keretekben.
//!
//! Minden 24 bites PCM minta felső bájtja egy jelölő (0x05 és 0xFA felváltva, keretenként),
//! alsó 16 bitje 16 egymást követő DSD bit az adott csatornából (a régebbi 8 bit a középső
//! bájtban). A DAC a jelölőkről ismeri fel, hogy DSD érkezik, és **változatlanul** DSD-ként
//! játssza le – így a DoP is bit-perfect. A PCM mintavétel a DSD bitráta tizenhatoda
//! (DSD64 → 176,4 kHz, DSD128 → 352,8 kHz, DSD256 → 705,6 kHz).

/// A DoP jelölők; keretenként váltakoznak, egy kereten belül minden csatornán azonosak.
pub const MARKERS: [u8; 2] = [0x05, 0xFA];

/// DSD „csend” minta (egyenletes 0/1 sűrűség, nulla egyenfeszültség).
pub const DSD_SILENCE: u8 = 0x69;

/// A DoP-hoz szükséges PCM mintavétel.
pub const fn pcm_rate(dsd_rate: u32) -> u32 {
    dsd_rate / 16
}

/// Állapottartó DoP kódoló: a jelölő váltakozása és a darabok határán maradt bájtok miatt
/// több hívásra osztva is pontosan ugyanazt adja, mint egyben.
#[derive(Debug, Clone)]
pub struct DopEncoder {
    channels: usize,
    marker: usize,
    pending: Vec<u8>,
}

impl DopEncoder {
    pub fn new(channels: usize) -> Self {
        assert!(channels > 0);
        Self { channels, marker: 0, pending: Vec::with_capacity(channels) }
    }

    /// Összefésült, MSB-elsős DSD bájtok → összefésült, jobbra igazított 24 bites DoP minták.
    pub fn encode(&mut self, dsd: &[u8], out: &mut Vec<i32>) {
        debug_assert_eq!(dsd.len() % self.channels, 0, "a darab egész keretekből áll");
        let ch = self.channels;
        let frame_bytes = 2 * ch;

        let mut data = dsd;
        let joined;
        if !self.pending.is_empty() {
            let mut v = std::mem::take(&mut self.pending);
            v.extend_from_slice(dsd);
            joined = v;
            data = &joined;
        }

        let frames = data.len() / frame_bytes;
        out.reserve(frames * ch);
        for f in 0..frames {
            let base = f * frame_bytes;
            let marker = MARKERS[self.marker];
            self.marker ^= 1;
            for c in 0..ch {
                let older = data[base + c];
                let newer = data[base + ch + c];
                out.push(sample(marker, older, newer));
            }
        }
        self.pending.clear();
        self.pending.extend_from_slice(&data[frames * frame_bytes..]);
    }

    /// A végén maradt fél keret kiegészítése DSD csenddel.
    pub fn flush(&mut self, out: &mut Vec<i32>) {
        if self.pending.is_empty() {
            return;
        }
        let ch = self.channels;
        let mut tail = std::mem::take(&mut self.pending);
        tail.resize(2 * ch, DSD_SILENCE);
        self.encode(&tail, out);
    }

    /// `frames` keretnyi DoP csend (a DAC így DSD módban marad, nincs kattanás).
    pub fn silence(&mut self, frames: usize, out: &mut Vec<i32>) {
        out.reserve(frames * self.channels);
        for _ in 0..frames {
            let marker = MARKERS[self.marker];
            self.marker ^= 1;
            for _ in 0..self.channels {
                out.push(sample(marker, DSD_SILENCE, DSD_SILENCE));
            }
        }
    }
}

/// Egy DoP minta jobbra igazítva, 24 bitről előjelkiterjesztve.
fn sample(marker: u8, older: u8, newer: u8) -> i32 {
    let raw = (u32::from(marker) << 16) | (u32::from(older) << 8) | u32::from(newer);
    ((raw << 8) as i32) >> 8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes24(s: i32) -> [u8; 3] {
        let b = s.to_le_bytes();
        [b[2], b[1], b[0]] // felső → alsó
    }

    #[test]
    fn rates() {
        assert_eq!(pcm_rate(2_822_400), 176_400);
        assert_eq!(pcm_rate(5_644_800), 352_800);
        assert_eq!(pcm_rate(11_289_600), 705_600);
    }

    #[test]
    fn markers_alternate_per_frame_and_data_is_kept() {
        let mut enc = DopEncoder::new(2);
        let mut out = Vec::new();
        // keret 1: L = AA BB, R = CC DD; keret 2: L = 11 22, R = 33 44
        enc.encode(&[0xAA, 0xCC, 0xBB, 0xDD, 0x11, 0x33, 0x22, 0x44], &mut out);
        assert_eq!(out.len(), 4);
        assert_eq!(bytes24(out[0]), [0x05, 0xAA, 0xBB]);
        assert_eq!(bytes24(out[1]), [0x05, 0xCC, 0xDD]);
        assert_eq!(bytes24(out[2]), [0xFA, 0x11, 0x22]);
        assert_eq!(bytes24(out[3]), [0xFA, 0x33, 0x44]);
        // 24 bites tartományban marad (előjelkiterjesztés)
        assert!(out.iter().all(|&s| (-(1 << 23)..(1 << 23)).contains(&s)));
    }

    #[test]
    fn split_input_gives_same_result_as_whole() {
        let data: Vec<u8> = (0..=255u8).cycle().take(2 * 1001).collect(); // páratlan keretszám
        let mut whole = Vec::new();
        let mut e1 = DopEncoder::new(2);
        e1.encode(&data, &mut whole);
        e1.flush(&mut whole);

        let mut parts = Vec::new();
        let mut e2 = DopEncoder::new(2);
        for chunk in data.chunks(2 * 7) {
            e2.encode(chunk, &mut parts);
        }
        e2.flush(&mut parts);
        assert_eq!(whole, parts);
        // 1001 bájt csatornánként → 501 keret, az utolsó csenddel kiegészítve
        assert_eq!(whole.len(), 501 * 2);
        assert_eq!(bytes24(*whole.last().unwrap())[2], DSD_SILENCE);
    }

    #[test]
    fn silence_continues_marker_sequence() {
        let mut enc = DopEncoder::new(1);
        let mut out = Vec::new();
        enc.encode(&[1, 2], &mut out);
        enc.silence(2, &mut out);
        let markers: Vec<u8> = out.iter().map(|&s| bytes24(s)[0]).collect();
        assert_eq!(markers, [0x05, 0xFA, 0x05]);
        assert_eq!(bytes24(out[1])[1..], [DSD_SILENCE, DSD_SILENCE]);
    }
}
