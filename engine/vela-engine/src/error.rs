//! A hangmotor hibatípusa. Az üzenetek magyarul, a felület hangnemében: mi történt.

use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("A fájl nem olvasható: {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("I/O hiba: {0}")]
    Stream(#[from] std::io::Error),

    #[error("Nem támogatott formátum: {0}")]
    Unsupported(String),

    #[error("Hibás fájl: {0}")]
    Malformed(String),

    #[error("Dekódolási hiba: {0}")]
    Decode(String),

    #[error("A kimeneti eszköz nem található: {0}")]
    DeviceNotFound(String),

    #[error("A kimeneti eszköz nem támogatja ezt a formátumot bit-perfect módon: {0}")]
    FormatNotSupported(String),

    #[error("Az eszközt egy másik alkalmazás kizárólagos módban használja.")]
    DeviceInUse,

    #[error("Kimeneti hiba: {0}")]
    Output(String),

    #[error("Hálózati hiba: {0}")]
    Network(String),
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }
}
