//! Windows-integráció a telepítőhöz és a frissítőhöz: parancsikon, a „Telepített alkalmazások”
//! bejegyzése, ismert mappák, és hogy fut-e még egy folyamat.
//!
//! Minden a felhasználó saját ágában (HKCU) és mappáiban történik: nem kell rendszergazda.

use crate::system_imp as imp;

/// A „Telepített alkalmazások” (Programok eltávolítása) egy bejegyzése.
#[derive(Debug, Clone)]
pub struct UninstallEntry {
    pub display_name: String,
    pub display_version: String,
    pub publisher: String,
    pub install_location: String,
    pub display_icon: String,
    pub uninstall_string: String,
    /// A telepített méret kilobájtban.
    pub estimated_size_kb: u32,
}

/// Ahol a Windows a bejegyzéseket tartja (HKCU alatt).
#[cfg_attr(not(windows), allow(dead_code))]
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// Egy ismert mappa útja: `desktop` (asztal), `programs` (a Start menü Programok mappája),
/// `user_program_files` (`%LOCALAPPDATA%\Programs`).
pub fn known_folder(name: String) -> anyhow::Result<String> {
    imp::known_folder(&name)
}

/// Parancsikon (`.lnk`) létrehozása vagy felülírása.
pub fn create_shortcut(path: String, target: String, arguments: String, working_dir: String, description: String) -> anyhow::Result<()> {
    imp::create_shortcut(&path, &target, &arguments, &working_dir, &description)
}

/// A bejegyzés írása a „Telepített alkalmazások” közé ([`key`]: pl. `Vela`).
pub fn register_uninstall(key: String, entry: UninstallEntry) -> anyhow::Result<()> {
    imp::register_uninstall(UNINSTALL, &key, &entry)
}

/// A bejegyzés törlése (ha nincs, az sem hiba).
pub fn unregister_uninstall(key: String) -> anyhow::Result<()> {
    imp::unregister_uninstall(UNINSTALL, &key)
}

/// A bejegyzett telepítés helye, ha van ilyen bejegyzés.
pub fn uninstall_location(key: String) -> Option<String> {
    imp::read_value(UNINSTALL, &key, "InstallLocation")
}

/// A bejegyzett verzió, ha van ilyen bejegyzés.
pub fn uninstall_version(key: String) -> Option<String> {
    imp::read_value(UNINSTALL, &key, "DisplayVersion")
}

/// Fut-e még a folyamat (a frissítés megvárja, hogy a régi Vela kilépjen).
#[flutter_rust_bridge::frb(sync)]
pub fn process_running(pid: u32) -> bool {
    imp::process_running(pid)
}

/// Az [`dir`] mappából futó folyamatok azonosítói (a hívót kivéve): fut-e még a telepített Vela.
#[flutter_rust_bridge::frb(sync)]
pub fn processes_in(dir: String) -> Vec<u32> {
    imp::processes_in(&dir)
}

/// A folyamat szabályos bezárása (az ablakai bezárást kapnak, mintha a felhasználó zárná be);
/// legfeljebb [`timeout_ms`] ideig vár. `true`, ha kilépett.
pub fn close_process(pid: u32, timeout_ms: u32) -> bool {
    imp::close_process(pid, timeout_ms)
}

/// A szabad hely bájtban azon a meghajtón, ahol a [`path`] van (a mappának nem kell léteznie).
#[flutter_rust_bridge::frb(sync)]
pub fn free_space(path: String) -> Option<u64> {
    imp::free_space(&path)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn uninstall_entry_round_trip() {
        let base = r"Software\Vela-teszt\Uninstall";
        let key = format!("Vela-{}", std::process::id());
        let e = UninstallEntry {
            display_name: "Vela".into(),
            display_version: "0.1.0".into(),
            publisher: "Vela".into(),
            install_location: r"D:\Telepítés\Vela".into(),
            display_icon: r"D:\Telepítés\Vela\vela.exe".into(),
            uninstall_string: r#""D:\Telepítés\Vela\vela.exe" --eltavolitas"#.into(),
            estimated_size_kb: 81_000,
        };
        imp::register_uninstall(base, &key, &e).unwrap();
        assert_eq!(imp::read_value(base, &key, "InstallLocation").as_deref(), Some(r"D:\Telepítés\Vela"));
        assert_eq!(imp::read_value(base, &key, "DisplayVersion").as_deref(), Some("0.1.0"));
        imp::unregister_uninstall(base, &key).unwrap();
        assert_eq!(imp::read_value(base, &key, "InstallLocation"), None);
        imp::unregister_uninstall(base, &key).unwrap();
        imp::unregister_uninstall(r"Software", "Vela-teszt").unwrap();
    }

    #[test]
    fn shortcut_and_folders() {
        let dir = std::env::temp_dir().join(format!("vela-ikon-teszt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lnk = dir.join("Vela.lnk");
        let target = std::env::current_exe().unwrap();
        create_shortcut(
            lnk.to_string_lossy().into_owned(),
            target.to_string_lossy().into_owned(),
            "--teszt".into(),
            dir.to_string_lossy().into_owned(),
            "Vela".into(),
        )
        .unwrap();
        assert!(std::fs::metadata(&lnk).unwrap().len() > 0);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!known_folder("programs".into()).unwrap().is_empty());
        assert!(known_folder("semmi".into()).is_err());
        assert!(process_running(std::process::id()));
        assert!(!process_running(u32::MAX - 1));
    }

    #[test]
    fn processes_and_free_space() {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().to_string_lossy().into_owned();
        // A saját folyamat nem számít, a lista nem tartalmazza.
        assert!(!processes_in(dir.clone()).contains(&std::process::id()));
        assert!(processes_in(r"Z:\nincs\ilyen\mappa".into()).is_empty());
        assert!(free_space(dir).unwrap() > 0);
        assert!(free_space(r"C:\nincs\ilyen\mappa\Vela".into()).is_some());
        assert!(!close_process(u32::MAX - 1, 10));
    }
}
