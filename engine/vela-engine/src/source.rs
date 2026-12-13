//! Források: egy fájl megnyitása és a minták darabonkénti kiolvasása.

use std::path::Path;

use crate::{Result, StreamInfo, dsd, pcm};

/// Egy kiolvasott darab.
#[derive(Debug, PartialEq, Eq)]
pub enum Chunk<'a> {
    /// Összefésült (interleaved) PCM minták, **jobbra igazítva**: az értékek a forrás
    /// bitmélységének tartományában vannak (24 bitnél −8 388 608 … 8 388 607), pontosan úgy,
    /// ahogy a fájlban.
    Pcm(&'a [i32]),
    /// DSD bájtok csatornánként összefésülve (L, R, L, R, …). Minden bájt 8 egymást követő
    /// DSD bit, **a legrégebbi bit a legfelső (MSB)**.
    Dsd(&'a [u8]),
}

/// Egy megnyitott hangforrás.
pub trait AudioSource: Send {
    fn info(&self) -> &StreamInfo;

    /// A következő darab, vagy `None` a forrás végén. Egy darab mindig egész számú keretet
    /// tartalmaz (minden csatornából ugyanannyit).
    fn next_chunk(&mut self) -> Result<Option<Chunk<'_>>>;

    /// Ugrás a `frame`-edik keretre (PCM: minta csatornánként, DSD: bit csatornánként).
    /// A fájl végén túli kérés a végére ugrik. Visszaadja a tényleges pozíciót: PCM-nél
    /// pontosan a kért, DSD-nél bájthatárra (8 bitre) lefelé kerekítve.
    fn seek(&mut self, frame: u64) -> Result<u64>;
}

/// Fájl megnyitása a kiterjesztés alapján: `.dsf` / `.dff` → DSD olvasó, minden más → PCM
/// dekódoló (a tartalom alapján ismeri fel a formátumot).
pub fn open(path: &Path) -> Result<Box<dyn AudioSource>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "dsf" => Ok(Box::new(dsd::DsdSource::open_dsf(path)?)),
        "dff" => Ok(Box::new(dsd::DsdSource::open_dff(path)?)),
        _ => Ok(Box::new(pcm::PcmSource::open(path)?)),
    }
}
