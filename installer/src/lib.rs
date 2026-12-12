//! A telepítő csomagformátuma.
//!
//! A telepítő (`vela-setup.exe`) végére fűzött csomag a Windows-build mappája: fájlonként a
//! relatív út, a méret és a tömörített (deflate) tartalom. A fájl legvégén egy záró blokk áll:
//! a [`MAGIC`] jel, a csomag hossza és SHA-256 ellenőrzőösszege. Így a telepítő egyetlen
//! `.exe`, és indításkor ellenőrzi, hogy a csomag sértetlen-e.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use sha2::{Digest, Sha256};

/// A záró blokk jele.
pub const MAGIC: &[u8; 8] = b"VELAPAK1";
/// A záró blokk hossza: jel, a csomag hossza (u64), SHA-256.
pub const TRAILER: u64 = 8 + 8 + 32;

/// A fájl végén talált csomag helye.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payload {
    pub offset: u64,
    pub len: u64,
    pub sha256: [u8; 32],
}

/// Egy mappa minden fájlja (relatív út, `/` elválasztóval), rendezve.
pub fn list_files(dir: &Path) -> io::Result<Vec<String>> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                walk(base, &path, out)?;
            } else {
                let rel = path.strip_prefix(base).map_err(io::Error::other)?;
                let rel = rel.to_str().ok_or_else(|| io::Error::other(format!("nem UTF-8 fájlnév: {}", rel.display())))?;
                out.push(rel.replace('\\', "/"));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out)?;
    out.sort();
    Ok(out)
}

/// A [`dir`] mappa becsomagolása az [`out`]-ba; a csomag hossza és ellenőrzőösszege.
pub fn pack(dir: &Path, out: &mut impl Write) -> io::Result<(u64, [u8; 32])> {
    let mut w = HashingWriter { inner: out, hash: Sha256::new(), len: 0 };
    for rel in list_files(dir)? {
        let data = fs::read(dir.join(&rel))?;
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
        enc.write_all(&data)?;
        let packed = enc.finish()?;
        w.write_all(&u32::try_from(rel.len()).map_err(io::Error::other)?.to_le_bytes())?;
        w.write_all(rel.as_bytes())?;
        w.write_all(&(data.len() as u64).to_le_bytes())?;
        w.write_all(&(packed.len() as u64).to_le_bytes())?;
        w.write_all(&packed)?;
    }
    Ok((w.len, w.hash.finalize().into()))
}

/// A záró blokk írása a csomag után.
pub fn write_trailer(out: &mut impl Write, len: u64, sha256: &[u8; 32]) -> io::Result<()> {
    out.write_all(MAGIC)?;
    out.write_all(&len.to_le_bytes())?;
    out.write_all(sha256)
}

/// A telepítő összeállítása: a [`stub`] (a `vela-setup.exe`), utána a [`dir`] csomagja.
pub fn build_installer(stub: &Path, dir: &Path, out: &Path) -> io::Result<()> {
    let mut w = BufWriter::new(File::create(out)?);
    io::copy(&mut File::open(stub)?, &mut w)?;
    let (len, sha256) = pack(dir, &mut w)?;
    write_trailer(&mut w, len, &sha256)?;
    w.flush()
}

/// A fájl végén lévő csomag megkeresése; `None`, ha nincs (pl. a puszta `vela-setup.exe`).
pub fn locate(file: &mut (impl Read + Seek)) -> io::Result<Option<Payload>> {
    let size = file.seek(SeekFrom::End(0))?;
    if size < TRAILER {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(size - TRAILER))?;
    let mut t = [0u8; TRAILER as usize];
    file.read_exact(&mut t)?;
    if &t[..8] != MAGIC {
        return Ok(None);
    }
    let len = u64::from_le_bytes(t[8..16].try_into().unwrap_or_default());
    let mut sha256 = [0u8; 32];
    sha256.copy_from_slice(&t[16..48]);
    let offset = (size - TRAILER).checked_sub(len).ok_or_else(|| io::Error::other("a csomag hossza hibás"))?;
    Ok(Some(Payload { offset, len, sha256 }))
}

/// Ép-e a csomag (az ellenőrzőösszeg egyezik-e).
pub fn verify(file: &mut (impl Read + Seek), p: &Payload) -> io::Result<bool> {
    file.seek(SeekFrom::Start(p.offset))?;
    let mut hash = Sha256::new();
    io::copy(&mut file.take(p.len), &mut HashSink(&mut hash))?;
    Ok(hash.finalize().as_slice() == p.sha256)
}

/// A csomag kibontása a [`dest`] mappába. A [`progress`] a kibontott és az összes bájtot kapja
/// (az összeset csak becsülve: a csomag hosszát).
pub fn unpack(file: &mut (impl Read + Seek), p: &Payload, dest: &Path, mut progress: impl FnMut(u64, u64)) -> io::Result<usize> {
    file.seek(SeekFrom::Start(p.offset))?;
    let mut r = BufReader::new(file.take(p.len));
    let mut files = 0;
    let mut read = 0u64;
    loop {
        let mut len = [0u8; 4];
        match r.read_exact(&mut len) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        }
        let name_len = u32::from_le_bytes(len) as usize;
        if name_len == 0 || name_len > 4096 {
            return Err(io::Error::other("hibás fájlnév a csomagban"));
        }
        let mut name = vec![0u8; name_len];
        r.read_exact(&mut name)?;
        let name = String::from_utf8(name).map_err(|_| io::Error::other("hibás fájlnév a csomagban"))?;
        let target = dest.join(safe_relative(&name)?);
        let mut sizes = [0u8; 16];
        r.read_exact(&mut sizes)?;
        let size = u64::from_le_bytes(sizes[..8].try_into().unwrap_or_default());
        let packed = u64::from_le_bytes(sizes[8..].try_into().unwrap_or_default());
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::new(File::create(&target)?);
        let written = io::copy(&mut DeflateDecoder::new((&mut r).take(packed)), &mut out)?;
        out.flush()?;
        if written != size {
            return Err(io::Error::other(format!("sérült fájl a csomagban: {name}")));
        }
        files += 1;
        read += 4 + name_len as u64 + 16 + packed;
        progress(read, p.len);
    }
    Ok(files)
}

/// Csak a csomag mappáján belüli relatív utat fogad el (nincs `..`, meghajtó vagy gyökér).
fn safe_relative(name: &str) -> io::Result<PathBuf> {
    let path = Path::new(name);
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Normal(part) => out.push(part),
            _ => return Err(io::Error::other(format!("tiltott út a csomagban: {name}"))),
        }
    }
    if out.as_os_str().is_empty() {
        return Err(io::Error::other("üres út a csomagban"));
    }
    Ok(out)
}

/// Egy fájl SHA-256-ja kis betűs hexában.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut HashSink(&mut hash))?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

struct HashingWriter<'a, W: Write> {
    inner: &'a mut W,
    hash: Sha256,
    len: u64,
}

impl<W: Write> Write for HashingWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hash.update(&buf[..n]);
        self.len += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

struct HashSink<'a>(&'a mut Sha256);

impl Write for HashSink<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vela-setup-teszt-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn packs_and_unpacks_a_folder_after_a_stub() {
        let src = temp("forras");
        fs::write(src.join("vela.exe"), b"MZ exe").unwrap();
        fs::create_dir_all(src.join("data/flutter_assets/fonts")).unwrap();
        fs::write(src.join("data/app.so"), vec![7u8; 300_000]).unwrap();
        fs::write(src.join("data/flutter_assets/fonts/Ékezetes név.ttf"), b"betu").unwrap();
        fs::write(src.join("data/flutter_assets/ures"), b"").unwrap();

        let mut exe = b"STUB".repeat(1000);
        let (len, sha) = pack(&src, &mut exe).unwrap();
        write_trailer(&mut exe, len, &sha).unwrap();
        let mut f = Cursor::new(exe);
        let p = locate(&mut f).unwrap().expect("van csomag");
        assert_eq!(p.offset, 4000);
        assert!(verify(&mut f, &p).unwrap());

        let dest = temp("cel");
        let mut last = (0, 0);
        let n = unpack(&mut f, &p, &dest, |a, b| last = (a, b)).unwrap();
        assert_eq!(n, 4);
        assert_eq!(last, (p.len, p.len), "a végén a teljes hossz");
        assert_eq!(list_files(&dest).unwrap(), list_files(&src).unwrap());
        assert_eq!(fs::read(dest.join("data/app.so")).unwrap(), vec![7u8; 300_000]);
        assert_eq!(fs::read(dest.join("data/flutter_assets/fonts/Ékezetes név.ttf")).unwrap(), b"betu");
        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn a_bare_stub_has_no_payload_and_damage_is_detected() {
        assert_eq!(locate(&mut Cursor::new(b"csak a stub, csomag nelkul az exe vegen".to_vec())).unwrap(), None);

        let src = temp("serult");
        fs::write(src.join("a.txt"), b"hello").unwrap();
        let mut exe = b"STUB".to_vec();
        let (len, sha) = pack(&src, &mut exe).unwrap();
        write_trailer(&mut exe, len, &sha).unwrap();
        exe[10] ^= 0xff;
        let mut f = Cursor::new(exe);
        let p = locate(&mut f).unwrap().unwrap();
        assert!(!verify(&mut f, &p).unwrap());
        let _ = fs::remove_dir_all(&src);
    }

    #[test]
    fn paths_outside_the_folder_are_refused() {
        for bad in ["../kint.txt", "/gyoker.txt", "C:/Windows/x.dll", "a/../../b"] {
            let mut payload = Vec::new();
            payload.extend_from_slice(&(bad.len() as u32).to_le_bytes());
            payload.extend_from_slice(bad.as_bytes());
            payload.extend_from_slice(&0u64.to_le_bytes());
            payload.extend_from_slice(&0u64.to_le_bytes());
            let len = payload.len() as u64;
            let mut f = Cursor::new(payload);
            let p = Payload { offset: 0, len, sha256: [0; 32] };
            let dest = temp("tiltott");
            assert!(unpack(&mut f, &p, &dest, |_, _| {}).is_err(), "{bad}");
            let _ = fs::remove_dir_all(&dest);
        }
    }
}
