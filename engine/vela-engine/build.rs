//! Az ASIO-kimenet csak akkor fordul be, ha a `VELA_ASIO_SDK` környezeti változó a Steinberg ASIO
//! SDK mappájára mutat (az SDK licence miatt nem lehet a repóban). Nélküle az ASIO-modul üres:
//! nincs ASIO-eszköz, minden más ugyanúgy működik.

use std::path::PathBuf;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(vela_asio)");
    println!("cargo:rerun-if-env-changed=VELA_ASIO_SDK");
    println!("cargo:rerun-if-changed=asio/vela_asio.cpp");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Some(dir) = std::env::var_os("VELA_ASIO_SDK").map(PathBuf::from) else { return };
    // A kicsomagolt mappa (ASIOSDK) vagy a szülője is jó.
    let Some(sdk) = [dir.clone(), dir.join("ASIOSDK")].into_iter().find(|d| d.join("common/asio.h").is_file()) else {
        println!("cargo:warning=VELA_ASIO_SDK={}: nincs benne common/asio.h, az ASIO kimarad", dir.display());
        return;
    };
    let src = |p: &str| -> PathBuf {
        let f = sdk.join(p);
        println!("cargo:rerun-if-changed={}", f.display());
        f
    };
    cc::Build::new()
        .cpp(true)
        .file("asio/vela_asio.cpp")
        .file(src("common/asio.cpp"))
        .file(src("host/asiodrivers.cpp"))
        .file(src("host/pc/asiolist.cpp"))
        // Az SDK fejlécei a gyökérhez képest is hivatkoznak egymásra (host/pc/asiolist.h).
        .include(&sdk)
        .include(sdk.join("common"))
        .include(sdk.join("host"))
        .include(sdk.join("host/pc"))
        .define("WIN32", None)
        .define("_CRT_SECURE_NO_DEPRECATE", None)
        .warnings(false)
        .compile("vela_asio");
    for lib in ["ole32", "advapi32", "user32"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    println!("cargo:rustc-cfg=vela_asio");
}
