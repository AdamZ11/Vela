//! A telepítő összeállítása: `vela-pack --stub vela-setup.exe --dir <Windows-build> --out
//! Vela-Setup-0.1.0.exe`. Mellé írja a `.sha256` fájlt (a frissítő ezzel ellenőriz).

use std::path::PathBuf;

fn main() {
    let mut stub = None;
    let mut dir = None;
    let mut out = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--stub") => stub = args.next().map(PathBuf::from),
            Some("--dir") => dir = args.next().map(PathBuf::from),
            Some("--out") => out = args.next().map(PathBuf::from),
            _ => fail(&format!("ismeretlen kapcsoló: {}", a.to_string_lossy())),
        }
    }
    let (Some(stub), Some(dir), Some(out)) = (stub, dir, out) else {
        fail("használat: vela-pack --stub <vela-setup.exe> --dir <Windows-build mappa> --out <Vela-Setup-x.y.z.exe>");
    };
    if !dir.join("vela.exe").is_file() {
        fail(&format!("nincs vela.exe itt: {}", dir.display()));
    }
    if let Err(e) = vela_setup::build_installer(&stub, &dir, &out) {
        fail(&format!("a telepítő nem állt össze: {e}"));
    }
    let hash = vela_setup::sha256_file(&out).unwrap_or_else(|e| fail(&format!("az ellenőrzőösszeg nem számolható: {e}")));
    let name = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut sum = out.clone().into_os_string();
    sum.push(".sha256");
    if let Err(e) = std::fs::write(&sum, format!("{hash} *{name}\n")) {
        fail(&format!("a .sha256 nem írható: {e}"));
    }
    let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    println!("{} ({:.1} MB), sha256 {hash}", out.display(), size as f64 / 1_048_576.0);
}

fn fail(message: &str) -> ! {
    eprintln!("vela-pack: {message}");
    std::process::exit(2);
}
