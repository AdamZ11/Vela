# Közös Flutter-csomagok

A Windows és az Android app közös kódja.

| Csomag | Tartalom |
|---|---|
| [`vela_engine`](vela_engine/) | A Rust hangmotor Dart-kötése (flutter_rust_bridge): lejátszó, események, címkék és borító, kimeneti eszközök, a formátumok és a jelút magyar feliratai. |
| [`vela_ui`](vela_ui/) | Design rendszer: tokenek (generált), sötét téma, ikonok, formátumcímke, jelút panel, folyamatjelző, gombok. |
| [`vela_api`](vela_api/) | A szerver API kliense (tiszta Dart, `http`): modellek az `api/openapi.json` alapján, belépés, párosítás, zenetár, keresés, kedvencek, előzmények, stream- és borítócímek; a hibák egységes `ApiException`-ként jönnek. |

## A Rust-kötés újragenerálása

Ha a `vela_engine/rust/src/api/` változik:

```powershell
cargo install flutter_rust_bridge_codegen --version 2.13.0 --locked
cd packages\vela_engine
flutter_rust_bridge_codegen generate
```

A generált fájlok (`rust/src/frb_generated.rs`, `lib/src/rust/`) a repóban vannak; kézzel nem
szerkesztjük őket.

## Tesztek

```powershell
cd packages\vela_engine; flutter test
cd packages\vela_ui; flutter test
cd packages\vela_api; dart test
```

A `vela_engine` mDNS-tesztje a saját hirdetését keresi meg a hálózaton, ezért alapból kimarad:

```powershell
cd packages\vela_engine\rust; cargo test -- --ignored
```
