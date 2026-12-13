//! # Vela hangmotor
//!
//! A Windows és az Android app közös hangmotorja. Alapelv: a minták a forrásfájltól a
//! kimeneti eszközig **módosítás nélkül** jutnak el (bit-perfect), hacsak a felhasználó nem
//! kapcsol be olyan funkciót, ami ezt kizárja (EQ, hangerő-kiegyenlítés, Automix) – ezt a
//! [`bitperfect`] modul mondja meg pontosan.
//!
//! Felépítés:
//! - [`input`] – honnan jön a szám (helyi fájl vagy a szerver), bájtforrásként
//! - [`http`] – hangfájl a szerverről, háttérletöltéssel és `Range` kérésekkel
//! - [`source`] – szám megnyitása → [`source::AudioSource`] (PCM vagy DSD adatfolyam)
//! - [`pcm`] – PCM dekódolás (FLAC, ALAC, WAV, AIFF, MKA) a Symphoniával, bit-pontosan
//! - [`dsd`] – DSF és DFF (DSDIFF) olvasó
//! - [`dop`] – DSD csomagolása PCM keretekbe (DoP 1.1)
//! - [`pack`] – minták → a kimeneti eszköz bájtformátuma, veszteség nélkül
//! - [`verify`] – dekódolás ellenőrzése (FLAC MD5)
//! - [`meta`] – címkék és borító a helyi fájlokból
//! - [`bitperfect`] – a jelút bit-perfect állapotának megállapítása
//! - [`output`] – kimenetek (Windows: WASAPI kizárólagos mód)
//! - [`player`] – lejátszó: sor, szünet, tekerés, hézagmentes váltás

pub mod bitperfect;
pub mod dop;
pub mod dsd;
pub mod dsd2pcm;
pub mod error;
pub mod format;
pub mod http;
pub mod input;
pub mod meta;
pub mod mqa;
pub mod output;
pub mod pack;
pub mod pcm;
pub mod player;
pub mod source;
pub mod stretch;
pub mod transcoded;
pub mod verify;

pub use error::{Error, Result};
pub use format::{SampleKind, StreamInfo};
pub use input::Location;
pub use source::{AudioSource, Chunk, open, open_location};
