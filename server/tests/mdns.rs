//! A helyi hálózati hirdetés: egy böngésző (mint az appok) megtalálja-e a szervert. Hálózati
//! csatoló kell hozzá, ezért csak kérésre fut: `cargo test -p vela-server --test mdns -- --ignored`.

use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use vela_server::mdns::{Advert, SERVICE_TYPE};

#[test]
#[ignore = "hálózati csatoló kell hozzá"]
fn browser_finds_the_server() {
    let advert = Advert::start("Vela teszt 42", 18_080).unwrap();
    let browser = ServiceDaemon::new().unwrap();
    let events = browser.browse(SERVICE_TYPE).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let found = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "10 mp alatt sem találta meg");
        if let Ok(ServiceEvent::ServiceResolved(info)) = events.recv_timeout(left)
            && info.get_fullname().starts_with("Vela teszt 42.")
        {
            break info;
        }
    };
    assert_eq!(found.get_port(), 18_080);
    assert_eq!(found.get_property_val_str("name"), Some("Vela teszt 42"));
    assert_eq!(found.get_property_val_str("api"), Some("/api"));
    assert!(!found.get_addresses().is_empty());
    let _ = browser.shutdown();
    advert.stop();
}
