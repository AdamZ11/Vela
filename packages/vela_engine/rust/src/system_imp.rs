//! A Windows-integráció megvalósítása (az `api::system` hívja; itt nem látja a kódgenerátor).

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
pub use other::*;

#[cfg(windows)]
mod win {
    use crate::api::system::UninstallEntry;
    use anyhow::{Context, bail};
    use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, STILL_ACTIVE};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW,
        RegDeleteTreeW, RegGetValueW, RegSetValueExW,
    };
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE};
    use windows::core::BOOL;
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_UserProgramFiles, IShellLinkW, KF_FLAG_CREATE, SHGetKnownFolderPath, ShellLink};
    use windows::core::{HSTRING, Interface, PCWSTR};

    pub fn known_folder(name: &str) -> anyhow::Result<String> {
        let id = match name {
            "desktop" => FOLDERID_Desktop,
            "programs" => FOLDERID_Programs,
            "user_program_files" => FOLDERID_UserProgramFiles,
            _ => bail!("ismeretlen mappa: {name}"),
        };
        // SAFETY: a visszakapott szöveget a rendszer foglalta; átmásolás után felszabadítjuk.
        unsafe {
            let p = SHGetKnownFolderPath(&id, KF_FLAG_CREATE, None).with_context(|| format!("a(z) {name} mappa nem található"))?;
            let s = p.to_string();
            CoTaskMemFree(Some(p.0 as _));
            Ok(s?)
        }
    }

    pub fn create_shortcut(path: &str, target: &str, arguments: &str, working_dir: &str, description: &str) -> anyhow::Result<()> {
        // SAFETY: COM-hívások ugyanazon a szálon; a felület a blokk végéig él.
        unsafe {
            // Már inicializált szálon (pl. a Flutter fő szála) is jó: a hibát nem vesszük figyelembe.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).context("a parancsikon nem hozható létre")?;
            link.SetPath(&HSTRING::from(target))?;
            link.SetArguments(&HSTRING::from(arguments))?;
            link.SetWorkingDirectory(&HSTRING::from(working_dir))?;
            link.SetDescription(&HSTRING::from(description))?;
            link.SetIconLocation(&HSTRING::from(target), 0)?;
            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(path), true).with_context(|| format!("a parancsikon nem menthető: {path}"))?;
        }
        Ok(())
    }

    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: a kulcsot mi nyitottuk meg.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn create_key(path: &str) -> anyhow::Result<Key> {
        let mut key = HKEY::default();
        // SAFETY: a kimeneti kulcsot a Key zárja be.
        unsafe {
            RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut key, None)
                .ok()
                .with_context(|| format!("a beállításjegyzék nem írható: {path}"))?;
        }
        Ok(Key(key))
    }

    fn set(key: &Key, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> anyhow::Result<()> {
        // SAFETY: az adat a hívás idejére él.
        unsafe { RegSetValueExW(key.0, &HSTRING::from(name), None, kind, Some(data)).ok().with_context(|| format!("a(z) {name} nem írható")) }
    }

    fn set_str(key: &Key, name: &str, value: &str) -> anyhow::Result<()> {
        let bytes: Vec<u8> = value.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect();
        set(key, name, REG_SZ, &bytes)
    }

    fn set_dword(key: &Key, name: &str, value: u32) -> anyhow::Result<()> {
        set(key, name, REG_DWORD, &value.to_le_bytes())
    }

    pub fn register_uninstall(base: &str, name: &str, e: &UninstallEntry) -> anyhow::Result<()> {
        let key = create_key(&format!(r"{base}\{name}"))?;
        set_str(&key, "DisplayName", &e.display_name)?;
        set_str(&key, "DisplayVersion", &e.display_version)?;
        set_str(&key, "Publisher", &e.publisher)?;
        set_str(&key, "InstallLocation", &e.install_location)?;
        set_str(&key, "DisplayIcon", &e.display_icon)?;
        set_str(&key, "UninstallString", &e.uninstall_string)?;
        set_dword(&key, "EstimatedSize", e.estimated_size_kb)?;
        set_dword(&key, "NoModify", 1)?;
        set_dword(&key, "NoRepair", 1)?;
        Ok(())
    }

    pub fn unregister_uninstall(base: &str, name: &str) -> anyhow::Result<()> {
        // SAFETY: egyszerű hívás érvényes szövegekkel.
        let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{base}\{name}"))) };
        if r.is_ok() || r == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(anyhow::Error::from(windows::core::Error::from(r.to_hresult())).context("a bejegyzés nem törölhető"))
        }
    }

    pub fn read_value(base: &str, name: &str, value: &str) -> Option<String> {
        let subkey = HSTRING::from(format!(r"{base}\{name}"));
        let value = HSTRING::from(value);
        let mut buf = vec![0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: a puffer és a hossza egyezik; a rendszer legfeljebb ennyit ír.
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, &subkey, &value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)).ok().ok()?;
        }
        let chars = (len as usize / 2).saturating_sub(1).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..chars]))
    }

    pub fn process_running(pid: u32) -> bool {
        // SAFETY: a megnyitott kezelőt lezárjuk.
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let mut code = 0u32;
            let alive = GetExitCodeProcess(h, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
            let _ = CloseHandle(h);
            alive
        }
    }

    fn image_path(pid: u32) -> Option<String> {
        // SAFETY: a kezelőt lezárjuk; a puffer hossza a hívásban szerepel.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = vec![0u16; 1024];
            let mut len = buf.len() as u32;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            r.ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    fn normalized(path: &str) -> String {
        path.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase()
    }

    pub fn processes_in(dir: &str) -> Vec<u32> {
        let prefix = format!("{}\\", normalized(dir));
        let me = std::process::id();
        let mut out = Vec::new();
        // SAFETY: a pillanatképet lezárjuk; a bejegyzés mérete be van állítva.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return out;
            };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more {
                let pid = e.th32ProcessID;
                if pid != me && pid != 0
                    && let Some(path) = image_path(pid)
                    && normalized(&path).starts_with(&prefix)
                {
                    out.push(pid);
                }
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    unsafe extern "system" fn post_close(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let mut owner = 0u32;
        // SAFETY: a hwnd az EnumWindows-tól jön; az üzenetküldés nem vár.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            if owner == lparam.0 as u32 {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        BOOL(1)
    }

    pub fn close_process(pid: u32, timeout_ms: u32) -> bool {
        if !process_running(pid) {
            return false;
        }
        // SAFETY: a visszahívás csak a kapott ablakokkal dolgozik.
        unsafe {
            let _ = EnumWindows(Some(post_close), LPARAM(pid as isize));
        }
        let until = std::time::Instant::now() + std::time::Duration::from_millis(u64::from(timeout_ms));
        while std::time::Instant::now() < until {
            if !process_running(pid) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        !process_running(pid)
    }

    pub fn free_space(path: &str) -> Option<u64> {
        // A legközelebbi létező szülőmappa (a cél még nem létezik).
        let mut p = std::path::PathBuf::from(path);
        while !p.exists() {
            if !p.pop() {
                return None;
            }
        }
        let mut free = 0u64;
        // SAFETY: a kimeneti változó a hívás idejére él.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(p.as_os_str()), Some(&mut free), None, None).ok()? };
        Some(free)
    }
}

#[cfg(not(windows))]
mod other {
    use crate::api::system::UninstallEntry;

    pub fn known_folder(_name: &str) -> anyhow::Result<String> {
        anyhow::bail!("csak Windowson")
    }

    pub fn create_shortcut(_path: &str, _target: &str, _arguments: &str, _working_dir: &str, _description: &str) -> anyhow::Result<()> {
        anyhow::bail!("csak Windowson")
    }

    pub fn register_uninstall(_base: &str, _name: &str, _e: &UninstallEntry) -> anyhow::Result<()> {
        anyhow::bail!("csak Windowson")
    }

    pub fn unregister_uninstall(_base: &str, _name: &str) -> anyhow::Result<()> {
        Ok(())
    }

    pub fn read_value(_base: &str, _name: &str, _value: &str) -> Option<String> {
        None
    }

    pub fn process_running(_pid: u32) -> bool {
        false
    }

    pub fn processes_in(_dir: &str) -> Vec<u32> {
        Vec::new()
    }

    pub fn close_process(_pid: u32, _timeout_ms: u32) -> bool {
        false
    }

    pub fn free_space(_path: &str) -> Option<u64> {
        None
    }
}
