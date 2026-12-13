//! A Vela telepítője (Windows): kibontja a végére fűzött csomagot egy ideiglenes mappába, és
//! onnan elindítja a Velát telepítő módban (`--telepites`). A képernyőket maga az app rajzolja;
//! a kapott kapcsolókat (pl. `--frissites`) továbbadja. A végén törli az ideiglenes mappát.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            show_error(&e);
            std::process::exit(1);
        }
    }
}

fn run() -> Result<i32, String> {
    // A munkamappa ne maradjon a telepített Vela mappájában (frissítéskor onnan indít a régi
    // app): amíg egy folyamat ott „áll”, a mappa nem nevezhető át, és a csere nem sikerül.
    let _ = std::env::set_current_dir(std::env::temp_dir());
    let exe = std::env::current_exe().map_err(|e| format!("A telepítő nem találja önmagát: {e}"))?;
    let mut file = File::open(&exe).map_err(|e| format!("A telepítő nem olvasható: {e}"))?;
    let payload = vela_setup::locate(&mut file)
        .map_err(|e| format!("A telepítő nem olvasható: {e}"))?
        .ok_or("A telepítő hiányos: nincs benne a Vela. Töltsd le újra.")?;
    if !vela_setup::verify(&mut file, &payload).map_err(|e| format!("A telepítő nem olvasható: {e}"))? {
        return Err("A telepítő sérült (az ellenőrzőösszeg nem egyezik). Töltsd le újra.".into());
    }
    let dir = std::env::temp_dir().join(format!("vela-telepito-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Az ideiglenes mappa nem hozható létre: {e}"))?;
    let result = unpack_and_run(&mut file, &payload, &dir, &exe);
    remove_later(&dir);
    result
}

fn unpack_and_run(file: &mut File, payload: &vela_setup::Payload, dir: &Path, exe: &Path) -> Result<i32, String> {
    vela_setup::unpack(file, payload, dir, |_, _| {}).map_err(|e| format!("A Vela kibontása nem sikerült: {e}"))?;
    let app = dir.join("vela.exe");
    let status = Command::new(&app)
        .arg("--telepites")
        .arg("--forras")
        .arg(exe)
        .args(std::env::args_os().skip(1))
        .current_dir(dir)
        .status()
        .map_err(|e| format!("A telepítő képernyői nem indultak el: {e}"))?;
    Ok(status.code().unwrap_or(1))
}

/// Az ideiglenes mappa törlése (a telepítő app épp kiléphetett, a fájljait a rendszer még fogja).
fn remove_later(dir: &PathBuf) {
    for _ in 0..40 {
        if fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(windows)]
fn show_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "Vela telepítő".encode_utf16().chain(Some(0)).collect();
    // SAFETY: mindkét szöveg nullára végződő UTF-16, a hívás idejére élnek.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn show_error(message: &str) {
    eprintln!("{message}");
}
