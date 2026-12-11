//! DSD fájlok olvasása: DSF (Sony) és DFF (DSDIFF, Philips).
//!
//! Mindkettőt ugyanarra a formára hozzuk ([`Chunk::Dsd`]): csatornánként összefésült bájtok,
//! a legrégebbi bit a bájt legfelső bitje (MSB).
//!
//! - **DSF:** kis-endian fejléc; az adat csatornánkénti blokkokban (általában 4096 bájt) van,
//!   1 bites módban a bitek fordított sorrendűek (LSB = legrégebbi). Az utolsó blokk nullákkal
//!   van kitöltve, ezt a fejléc mintaszáma alapján levágjuk.
//! - **DFF:** nagy-endian „FRM8” konténer; a `DSD ` darab bájtonként összefésült, MSB-elsős.
//!   A DST-tömörített DFF nem támogatott.

use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use crate::format::{SampleKind, StreamInfo};
use crate::input::{ByteSource, FileBytes};
use crate::source::{AudioSource, Chunk};
use crate::{Error, Result};

/// Egyszerre kiolvasott bájtok csatornánként (DFF-nél), ill. legfeljebb egy blokk (DSF).
const DFF_READ_PER_CHANNEL: usize = 4096;

#[derive(Debug, Clone, Copy)]
enum Layout {
    Dsf { block_size: usize, lsb_first: bool },
    Dff,
}

pub struct DsdSource {
    reader: BufReader<Box<dyn ByteSource>>,
    info: StreamInfo,
    layout: Layout,
    /// Még kiolvasandó hasznos bájtok csatornánként.
    remaining_per_channel: u64,
    /// Hasznos bájtok csatornánként összesen.
    total_per_channel: u64,
    /// Az adat kezdete a fájlban.
    data_start: u64,
    /// Tekerés után a következő DSF blokk elejéből eldobandó bájtok csatornánként.
    skip_in_block: usize,
    block: Vec<u8>,
    out: Vec<u8>,
}

impl DsdSource {
    pub fn open_dsf(path: &Path) -> Result<Self> {
        Self::dsf(Box::new(FileBytes::open(path)?))
    }

    /// DSF tetszőleges bájtforrásból.
    pub fn dsf(bytes: Box<dyn ByteSource>) -> Result<Self> {
        let mut r = BufReader::new(bytes);

        expect_id(&mut r, b"DSD ", "DSF")?;
        let _header_size = read_u64_le(&mut r)?;
        let _file_size = read_u64_le(&mut r)?;
        let _metadata_ptr = read_u64_le(&mut r)?;

        expect_id(&mut r, b"fmt ", "DSF fmt")?;
        let fmt_size = read_u64_le(&mut r)?;
        if fmt_size < 52 {
            return Err(Error::Malformed(format!("DSF fmt darab túl rövid: {fmt_size}")));
        }
        let _version = read_u32_le(&mut r)?;
        let format_id = read_u32_le(&mut r)?;
        if format_id != 0 {
            return Err(Error::Unsupported(format!("DSF formátumazonosító: {format_id} (csak a nyers DSD támogatott)")));
        }
        let _channel_type = read_u32_le(&mut r)?;
        let channels = read_u32_le(&mut r)?;
        let rate = read_u32_le(&mut r)?;
        let bits_per_sample = read_u32_le(&mut r)?;
        let sample_count = read_u64_le(&mut r)?;
        let block_size = read_u32_le(&mut r)? as usize;
        let _reserved = read_u32_le(&mut r)?;
        if fmt_size > 52 {
            r.seek_relative((fmt_size - 52) as i64)?;
        }

        let lsb_first = match bits_per_sample {
            1 => true,
            8 => false,
            b => return Err(Error::Malformed(format!("DSF bitmélység: {b}"))),
        };
        validate_dsd(channels, rate)?;
        if block_size == 0 || block_size > 1 << 20 {
            return Err(Error::Malformed(format!("DSF blokkméret: {block_size}")));
        }

        expect_id(&mut r, b"data", "DSF data")?;
        let data_size = read_u64_le(&mut r)?.saturating_sub(12);
        let data_start = r.stream_position()?;
        let per_channel_bytes = sample_count.div_ceil(8);
        let stored_per_channel = data_size / u64::from(channels);
        if per_channel_bytes > stored_per_channel {
            return Err(Error::Malformed(format!(
                "a DSF mintaszám ({sample_count}) több, mint a tárolt adat"
            )));
        }

        Ok(Self {
            reader: r,
            info: StreamInfo {
                sample_rate: rate,
                channels: channels as u16,
                kind: SampleKind::Dsd { rate },
                total_frames: Some(sample_count),
                codec: "dsf".into(),
            },
            layout: Layout::Dsf { block_size, lsb_first },
            remaining_per_channel: per_channel_bytes,
            total_per_channel: per_channel_bytes,
            data_start,
            skip_in_block: 0,
            block: vec![0; block_size * channels as usize],
            out: Vec::with_capacity(block_size * channels as usize),
        })
    }

    pub fn open_dff(path: &Path) -> Result<Self> {
        Self::dff(Box::new(FileBytes::open(path)?))
    }

    /// DFF tetszőleges bájtforrásból.
    pub fn dff(bytes: Box<dyn ByteSource>) -> Result<Self> {
        let mut r = BufReader::new(bytes);

        expect_id(&mut r, b"FRM8", "DFF")?;
        let _form_size = read_u64_be(&mut r)?;
        expect_id(&mut r, b"DSD ", "DFF forma")?;

        let mut rate = None;
        let mut channels = None;
        loop {
            let id = read_id(&mut r)?;
            let size = read_u64_be(&mut r)?;
            match &id {
                b"PROP" => {
                    expect_id(&mut r, b"SND ", "DFF PROP")?;
                    let mut left = size.checked_sub(4).ok_or_else(|| Error::Malformed("DFF PROP méret".into()))?;
                    while left >= 12 {
                        let sub = read_id(&mut r)?;
                        let sub_size = read_u64_be(&mut r)?;
                        let padded = sub_size + (sub_size & 1);
                        left = left.checked_sub(12 + padded).ok_or_else(|| Error::Malformed("DFF PROP tartalom".into()))?;
                        match &sub {
                            b"FS  " => {
                                rate = Some(read_u32_be(&mut r)?);
                                skip(&mut r, padded - 4)?;
                            }
                            b"CHNL" => {
                                let mut n = [0u8; 2];
                                r.read_exact(&mut n)?;
                                channels = Some(u32::from(u16::from_be_bytes(n)));
                                skip(&mut r, padded - 2)?;
                            }
                            b"CMPR" => {
                                let kind = read_id(&mut r)?;
                                if &kind != b"DSD " {
                                    return Err(Error::Unsupported(format!(
                                        "tömörített DFF ({})",
                                        String::from_utf8_lossy(&kind).trim()
                                    )));
                                }
                                skip(&mut r, padded - 4)?;
                            }
                            _ => skip(&mut r, padded)?,
                        }
                    }
                    skip(&mut r, left)?;
                }
                b"DSD " => {
                    let rate = rate.ok_or_else(|| Error::Malformed("DFF: hiányzik a mintavétel (FS)".into()))?;
                    let channels = channels.ok_or_else(|| Error::Malformed("DFF: hiányzik a csatornaszám (CHNL)".into()))?;
                    validate_dsd(channels, rate)?;
                    let per_channel = size / u64::from(channels);
                    let data_start = r.stream_position()?;
                    return Ok(Self {
                        reader: r,
                        info: StreamInfo {
                            sample_rate: rate,
                            channels: channels as u16,
                            kind: SampleKind::Dsd { rate },
                            total_frames: Some(per_channel * 8),
                            codec: "dff".into(),
                        },
                        layout: Layout::Dff,
                        remaining_per_channel: per_channel,
                        total_per_channel: per_channel,
                        data_start,
                        skip_in_block: 0,
                        block: vec![0; DFF_READ_PER_CHANNEL * channels as usize],
                        out: Vec::new(),
                    });
                }
                b"DST " => return Err(Error::Unsupported("DST-tömörített DFF".into())),
                _ => skip(&mut r, size + (size & 1))?,
            }
        }
    }
}

impl AudioSource for DsdSource {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn next_chunk(&mut self) -> Result<Option<Chunk<'_>>> {
        if self.remaining_per_channel == 0 {
            return Ok(None);
        }
        let ch = usize::from(self.info.channels);
        match self.layout {
            Layout::Dsf { block_size, lsb_first } => {
                self.reader.read_exact(&mut self.block).map_err(|e| {
                    if e.kind() == std::io::ErrorKind::UnexpectedEof {
                        Error::Malformed("a DSF fájl rövidebb a fejlécben megadottnál".into())
                    } else {
                        Error::Stream(e)
                    }
                })?;
                // Tekerés után a blokk eleje nem kell (a `remaining` már a blokk elejétől számol).
                let take = block_size.min(self.remaining_per_channel as usize);
                let from = std::mem::take(&mut self.skip_in_block).min(take);
                self.out.clear();
                self.out.reserve((take - from) * ch);
                for i in from..take {
                    for c in 0..ch {
                        let b = self.block[c * block_size + i];
                        self.out.push(if lsb_first { b.reverse_bits() } else { b });
                    }
                }
                self.remaining_per_channel -= take as u64;
            }
            Layout::Dff => {
                let take = DFF_READ_PER_CHANNEL.min(self.remaining_per_channel as usize);
                let buf = &mut self.block[..take * ch];
                self.reader.read_exact(buf).map_err(|e| {
                    if e.kind() == std::io::ErrorKind::UnexpectedEof {
                        Error::Malformed("a DFF fájl rövidebb a fejlécben megadottnál".into())
                    } else {
                        Error::Stream(e)
                    }
                })?;
                self.out.clear();
                self.out.extend_from_slice(buf);
                self.remaining_per_channel -= take as u64;
            }
        }
        Ok(Some(Chunk::Dsd(&self.out)))
    }

    fn seek(&mut self, frame: u64) -> Result<u64> {
        let ch = u64::from(self.info.channels);
        let byte = (frame / 8).min(self.total_per_channel);
        match self.layout {
            Layout::Dsf { block_size, .. } => {
                let block = byte / block_size as u64;
                let block_start = block * block_size as u64;
                self.reader.seek(SeekFrom::Start(self.data_start + block_start * ch))?;
                self.remaining_per_channel = self.total_per_channel - block_start;
                self.skip_in_block = (byte - block_start) as usize;
            }
            Layout::Dff => {
                self.reader.seek(SeekFrom::Start(self.data_start + byte * ch))?;
                self.remaining_per_channel = self.total_per_channel - byte;
                self.skip_in_block = 0;
            }
        }
        Ok(byte * 8)
    }
}

fn validate_dsd(channels: u32, rate: u32) -> Result<()> {
    if !(1..=6).contains(&channels) {
        return Err(Error::Unsupported(format!("{channels} csatornás DSD")));
    }
    let base_ok = rate.is_multiple_of(44_100) || rate.is_multiple_of(48_000);
    if !base_ok || rate < 2_822_400 {
        return Err(Error::Malformed(format!("érvénytelen DSD mintavétel: {rate} Hz")));
    }
    Ok(())
}

fn read_id(r: &mut impl Read) -> Result<[u8; 4]> {
    let mut id = [0u8; 4];
    r.read_exact(&mut id)?;
    Ok(id)
}

fn expect_id(r: &mut impl Read, want: &[u8; 4], what: &str) -> Result<()> {
    let got = read_id(r)?;
    if &got != want {
        return Err(Error::Malformed(format!(
            "{what}: „{}” azonosító helyett „{}”",
            String::from_utf8_lossy(want),
            String::from_utf8_lossy(&got)
        )));
    }
    Ok(())
}

fn skip<R: Read + Seek>(r: &mut BufReader<R>, n: u64) -> Result<()> {
    r.seek_relative(i64::try_from(n).map_err(|_| Error::Malformed("túl nagy darabméret".into()))?)?;
    Ok(())
}

fn read_u32_le(r: &mut impl Read) -> Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64_le(r: &mut impl Read) -> Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_u32_be(r: &mut impl Read) -> Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_be_bytes(b))
}

fn read_u64_be(r: &mut impl Read) -> Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_be_bytes(b))
}

/// Szintetikus DSF/DFF fájlok a tesztekhez.
#[cfg(test)]
pub(crate) mod testfiles {
    /// DSF fájl bájtjai. `data`: csatornánként a DSD bájtok MSB-elsős formában; a függvény
    /// LSB-elsőssé fordítja és blokkokba rendezi, mint egy valódi DSF.
    pub fn dsf(rate: u32, data: &[Vec<u8>], block_size: usize) -> Vec<u8> {
        let ch = data.len();
        let per_ch = data[0].len();
        let blocks = per_ch.div_ceil(block_size).max(1);
        let data_len = blocks * block_size * ch;
        let mut out = Vec::new();
        out.extend_from_slice(b"DSD ");
        out.extend_from_slice(&28u64.to_le_bytes());
        out.extend_from_slice(&((28 + 52 + 12 + data_len) as u64).to_le_bytes());
        out.extend_from_slice(&0u64.to_le_bytes());
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&52u64.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(ch as u32).to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&((per_ch * 8) as u64).to_le_bytes());
        out.extend_from_slice(&(block_size as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&((12 + data_len) as u64).to_le_bytes());
        for b in 0..blocks {
            for channel in data {
                for i in 0..block_size {
                    let idx = b * block_size + i;
                    out.push(channel.get(idx).map_or(0, |v| v.reverse_bits()));
                }
            }
        }
        out
    }

    /// DFF fájl bájtjai (bájtonként összefésült, MSB-elsős adat). Tartalmaz egy ismeretlen,
    /// páratlan méretű darabot is a kitöltés (pad) teszteléséhez.
    pub fn dff(rate: u32, data: &[Vec<u8>]) -> Vec<u8> {
        let ch = data.len();
        let per_ch = data[0].len();
        let mut body = Vec::new();
        body.extend_from_slice(b"DSD ");
        // FVER
        body.extend_from_slice(b"FVER");
        body.extend_from_slice(&4u64.to_be_bytes());
        body.extend_from_slice(&0x0105_0000u32.to_be_bytes());
        // PROP
        let mut prop = Vec::new();
        prop.extend_from_slice(b"SND ");
        prop.extend_from_slice(b"FS  ");
        prop.extend_from_slice(&4u64.to_be_bytes());
        prop.extend_from_slice(&rate.to_be_bytes());
        prop.extend_from_slice(b"CHNL");
        prop.extend_from_slice(&((2 + 4 * ch) as u64).to_be_bytes());
        prop.extend_from_slice(&(ch as u16).to_be_bytes());
        for i in 0..ch {
            prop.extend_from_slice(if i == 0 { b"SLFT" } else { b"SRGT" });
        }
        prop.extend_from_slice(b"CMPR");
        prop.extend_from_slice(&20u64.to_be_bytes());
        prop.extend_from_slice(b"DSD ");
        prop.push(14);
        prop.extend_from_slice(b"not compressed");
        prop.push(0); // a 15 bájtos pascal-sztring páros hosszra kiegészítve: 4 + 1 + 14 + 1 = 20
        body.extend_from_slice(b"PROP");
        body.extend_from_slice(&(prop.len() as u64).to_be_bytes());
        body.extend_from_slice(&prop);
        // Ismeretlen, páratlan méretű darab
        body.extend_from_slice(b"COMT");
        body.extend_from_slice(&3u64.to_be_bytes());
        body.extend_from_slice(&[1, 2, 3, 0]);
        // DSD adat
        body.extend_from_slice(b"DSD ");
        body.extend_from_slice(&((per_ch * ch) as u64).to_be_bytes());
        for i in 0..per_ch {
            for channel in data {
                body.push(channel[i]);
            }
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"FRM8");
        out.extend_from_slice(&(body.len() as u64).to_be_bytes());
        out.extend_from_slice(&body);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::open;

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("vela-engine-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn pattern(len: usize, seed: u8) -> Vec<u8> {
        (0..len).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
    }

    fn read_all(path: &Path) -> (StreamInfo, Vec<u8>) {
        let mut src = open(path).unwrap();
        let info = src.info().clone();
        let mut all = Vec::new();
        while let Some(chunk) = src.next_chunk().unwrap() {
            match chunk {
                Chunk::Dsd(d) => all.extend_from_slice(d),
                Chunk::Pcm(_) => panic!("DSD helyett PCM"),
            }
        }
        (info, all)
    }

    fn interleave(data: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        for i in 0..data[0].len() {
            for ch in data {
                out.push(ch[i]);
            }
        }
        out
    }

    #[test]
    fn dsf_roundtrip_with_partial_last_block() {
        // 2,5 blokk csatornánként: az utolsó blokk kitöltését le kell vágni.
        let data = vec![pattern(10_240, 1), pattern(10_240, 7)];
        let path = temp_file("a.dsf", &testfiles::dsf(5_644_800, &data, 4096));
        let (info, all) = read_all(&path);
        assert_eq!(info.kind, SampleKind::Dsd { rate: 5_644_800 });
        assert_eq!(info.channels, 2);
        assert_eq!(info.total_frames, Some(10_240 * 8));
        assert_eq!(info.label(), "DSD128");
        assert_eq!(all, interleave(&data));
    }

    #[test]
    fn dff_roundtrip_with_odd_chunk() {
        let data = vec![pattern(5000, 3), pattern(5000, 9)];
        let path = temp_file("b.dff", &testfiles::dff(2_822_400, &data));
        let (info, all) = read_all(&path);
        assert_eq!(info.kind, SampleKind::Dsd { rate: 2_822_400 });
        assert_eq!(info.total_frames, Some(5000 * 8));
        assert_eq!(all, interleave(&data));
    }

    #[test]
    fn dsf_and_dff_of_same_audio_are_identical() {
        let data = vec![pattern(6000, 11), pattern(6000, 13)];
        let a = read_all(&temp_file("c.dsf", &testfiles::dsf(2_822_400, &data, 4096))).1;
        let b = read_all(&temp_file("c.dff", &testfiles::dff(2_822_400, &data))).1;
        assert_eq!(a, b);
    }

    #[test]
    fn truncated_dsf_is_reported() {
        let data = vec![pattern(8192, 1), pattern(8192, 2)];
        let mut bytes = testfiles::dsf(2_822_400, &data, 4096);
        bytes.truncate(bytes.len() - 100);
        let path = temp_file("d.dsf", &bytes);
        let mut src = open(&path).unwrap();
        let mut err = None;
        loop {
            match src.next_chunk() {
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(e) => {
                    err = Some(e);
                    break;
                }
            }
        }
        assert!(matches!(err, Some(Error::Malformed(_))), "{err:?}");
    }

    #[test]
    fn invalid_rate_is_rejected() {
        let data = vec![pattern(100, 1)];
        let path = temp_file("e.dsf", &testfiles::dsf(1_000_000, &data, 4096));
        assert!(matches!(open(&path), Err(Error::Malformed(_))));
    }
}
