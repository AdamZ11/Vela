//! A helyi hálózaton hirdető Vela-szerverek keresése (mDNS, `_vela._tcp.local.`).

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};

const SERVICE_TYPE: &str = "_vela._tcp.local.";

/// Egy megtalált szerver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundServer {
    /// A szerver neve (a TXT rekordból, ha nincs, a szolgáltatás nevéből).
    pub name: String,
    pub version: Option<String>,
    /// A legjobb cím a csatlakozáshoz (IPv4 előnyben), port nélkül.
    pub host: String,
    pub port: u16,
}

/// Szerverek keresése legfeljebb `timeout_ms` ideig. Ha a hálózat nem engedi (nincs csatoló,
/// tűzfal), üres a lista.
pub fn discover_servers(timeout_ms: u32) -> Vec<FoundServer> {
    let Ok(daemon) = ServiceDaemon::new() else { return Vec::new() };
    let Ok(events) = daemon.browse(SERVICE_TYPE) else {
        let _ = daemon.shutdown();
        return Vec::new();
    };
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.into());
    let mut found = BTreeMap::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        if let Ok(ServiceEvent::ServiceResolved(info)) = events.recv_timeout(left) {
            let addrs: Vec<IpAddr> = info.get_addresses().iter().map(|a| a.to_ip_addr()).collect();
            let Some(addr) = best_address(&addrs) else { continue };
            let fullname = info.get_fullname().to_string();
            let instance = fullname.strip_suffix(SERVICE_TYPE).unwrap_or(&fullname).trim_end_matches('.');
            let name = info.get_property_val_str("name").filter(|n| !n.is_empty()).unwrap_or(instance).to_string();
            let host = match addr {
                IpAddr::V6(v6) => format!("[{v6}]"),
                IpAddr::V4(v4) => v4.to_string(),
            };
            found.insert(
                fullname.clone(),
                FoundServer { name, version: info.get_property_val_str("version").map(str::to_string), host, port: info.get_port() },
            );
        }
    }
    let _ = daemon.stop_browse(SERVICE_TYPE);
    let _ = daemon.shutdown();
    found.into_values().collect()
}

/// IPv4 előnyben (egyszerűbb a felhasználónak), a link-local címek a végén.
fn best_address(addrs: &[IpAddr]) -> Option<IpAddr> {
    let rank = |a: &IpAddr| match a {
        IpAddr::V4(v4) if v4.is_loopback() => 4,
        IpAddr::V4(v4) if v4.is_link_local() => 2,
        IpAddr::V4(_) => 0,
        IpAddr::V6(v6) if (v6.segments()[0] & 0xffc0) == 0xfe80 => 3,
        IpAddr::V6(_) => 1,
    };
    addrs.iter().min_by_key(|a| rank(a)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_routable_ipv4() {
        let a: Vec<IpAddr> = ["fe80::1", "169.254.3.4", "192.168.1.20", "fd00::5"].iter().map(|s| s.parse().unwrap()).collect();
        assert_eq!(best_address(&a), Some("192.168.1.20".parse().unwrap()));
        let b: Vec<IpAddr> = ["fe80::1", "fd00::5"].iter().map(|s| s.parse().unwrap()).collect();
        assert_eq!(best_address(&b), Some("fd00::5".parse().unwrap()));
        assert_eq!(best_address(&[]), None);
    }

    /// Hálózati csatoló kell hozzá: `cargo test -p vela_engine_bridge -- --ignored`.
    #[test]
    #[ignore = "hálózati csatoló kell hozzá"]
    fn finds_an_advertised_server() {
        let daemon = ServiceDaemon::new().unwrap();
        let props = [("name", "Vela próba 7"), ("version", "0.1.0"), ("api", "/api")];
        let info = mdns_sd::ServiceInfo::new(SERVICE_TYPE, "Vela próba 7", "vela-proba-7.local.", "", 18_081, &props[..])
            .unwrap()
            .enable_addr_auto();
        daemon.register(info).unwrap();
        let found = discover_servers(3000);
        let _ = daemon.shutdown();
        let s = found.iter().find(|s| s.name == "Vela próba 7").expect("nem találta");
        assert_eq!(s.port, 18_081);
        assert_eq!(s.version.as_deref(), Some("0.1.0"));
        assert!(!s.host.is_empty());
    }
}
