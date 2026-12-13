//! Hirdetés a helyi hálózaton (mDNS / DNS-SD, `_vela._tcp`): az appok belépőképernyője így
//! magától megtalálja a szervert.
//!
//! Dockerben csak gazdagép-hálózattal (`network_mode: host`) működik: a konténer saját
//! hálózatából a csoportos címzésű csomagok nem jutnak ki. Ha nem találják meg, az appokban a
//! szerver címe kézzel is megadható.

use mdns_sd::{ServiceDaemon, ServiceInfo};

pub const SERVICE_TYPE: &str = "_vela._tcp.local.";

/// A gépnév a hirdetéshez: kisbetűs, csak betű, szám és kötőjel (`Vela 01` → `vela-01.local.`).
pub fn host_name(name: &str) -> String {
    let mut out = String::new();
    for c in crate::text::key(name).chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-');
    let out = if out.is_empty() { "vela" } else { out };
    format!("{out}.local.")
}

/// A hirdetés; amíg él, a szerver látszik a hálózaton.
pub struct Advert {
    daemon: ServiceDaemon,
}

impl Advert {
    /// Hirdetés a gép összes hálózati címén. A TXT rekordban: a szerver neve, verziója, az API útja.
    pub fn start(name: &str, port: u16) -> anyhow::Result<Self> {
        let daemon = ServiceDaemon::new()?;
        let props = [("name", name), ("version", env!("CARGO_PKG_VERSION")), ("api", "/api")];
        let info = ServiceInfo::new(SERVICE_TYPE, name, &host_name(name), "", port, &props[..])?.enable_addr_auto();
        daemon.register(info)?;
        tracing::info!("hirdetés a helyi hálózaton: {name} ({SERVICE_TYPE}, port {port})");
        Ok(Self { daemon })
    }

    pub fn stop(self) {
        let _ = self.daemon.shutdown();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn host_names() {
        assert_eq!(super::host_name("Vela"), "vela.local.");
        assert_eq!(super::host_name("Nappali Szerver 01"), "nappali-szerver-01.local.");
        assert_eq!(super::host_name("Ő & Én"), "o-and-en.local.");
        assert_eq!(super::host_name("!!!"), "vela.local.");
    }
}
