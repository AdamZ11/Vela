# Vela

Saját üzemeltetésű, audiofil zenelejátszó rendszer a saját, túlnyomórészt veszteségmentes
zenetárhoz (FLAC, ALAC, AIFF, MKA, DSF/DFF) és videoklipekhez. A zene a saját gépeden marad; a
Vela a szerverről szolgálja ki az appoknak, és **bit-perfect** módon juttatja el a DAC-ig.

## Részek és letöltés

**Weboldal: [adamz11.github.io/Vela](https://adamz11.github.io/Vela/)**

Egy tároló, három külön kiadású rész. Mindegyiknek saját címkéje és kiadása van a
[Kiadások](https://github.com/AdamZ11/Vela/releases) oldalon.

| Rész | Mit tud | Kiadás | Címke |
|---|---|---|---|
| **Szerver** | szkennel, elemez, streamel; webes admin felület | Docker-kép (`ghcr.io/adamz11/vela-server`), Windows- és Linux-bináris | `server-vX.Y.Z` |
| **Windows app** | WASAPI kizárólagos mód, ASIO, natív DSD, Automix, Connect | `Vela-Setup-X.Y.Z.exe` (magától frissül) | `windows-vX.Y.Z` |
| **Android app** | saját USB-DAC-meghajtó (bit-perfect minden telefonon), offline, Connect | `Vela-X.Y.Z.apk` | `android-vX.Y.Z` |

- **Szerver telepítése**: [`deploy/README.md`](deploy/README.md) (docker compose, első admin,
  távoli elérés VPN-en át).
- **Windows**: töltsd le és futtasd a telepítőt. Nincs aláírva, ezért a SmartScreen első
  futtatáskor figyelmeztet („További információ” → „Futtatás mindenképp”). Utána az app maga
  frissül.
- **Android**: a telefonon engedélyezd az ismeretlen forrásból telepítést a böngészőnek vagy a
  fájlkezelőnek, és nyisd meg az APK-t.

## Amit a Vela tud

- **Bit-perfect lejátszás**: Windowson WASAPI kizárólagos módban vagy ASIO-n, Androidon a saját
  USB-meghajtóval, a rendszer keverője nélkül (UAC1/UAC2 DAC-ok, DSD DoP-pal). A jelút mindig
  látszik: a forrástól a DAC-ig, és hogy bit-perfect-e.
- **DAC-felismerés**: a DAC kiemelve a kimenetek közt; adatlap (mintavételek, bitmélység, DSD,
  óra, hangerő); a DAC saját, hardveres hangereje, így a jel érintetlen marad.
- **Verziók**: egy album több kiadása (remaster, hi-res, MQA) egy helyen, váltás lejátszás közben.
- **Automix**: átmenetek a számok között a zeneelemzés (tempó, hangnem, intro/outro) alapján.
- **Connect**: a lejátszás átadása az eszközök között, távirányítás telefonról.
- **Zeneelemzés**: tempó, hangnem, hangosság, hangulat, műfaj, hasonlóság (helyi gépen, Essentia).
- **Távoli hallgatás**: mobilneten FLAC 16 bit vagy Opus, otthon mindig az eredeti fájl.

## Mappaszerkezet

| Mappa | Tartalom | Technológia |
|---|---|---|
| [`server/`](server/) | a Vela-szerver | Rust (axum), PostgreSQL + pgvector |
| [`analyzer/`](analyzer/) | helyi zeneelemző worker (BPM, hangnem, hangulat, hasonlóság) | Python, Essentia |
| [`admin-web/`](admin-web/) | webes admin felület | React, Vite, TypeScript |
| [`app-windows/`](app-windows/) | Windows lejátszó app | Flutter |
| [`app-android/`](app-android/) | Android lejátszó app | Flutter |
| [`packages/`](packages/) | a két app közös Flutter-csomagjai (felület, API-kliens, hangmotor-kötés, közös mag) | Flutter / Dart |
| [`engine/`](engine/) | közös hangmotor: dekódolás, DSP, bit-perfect kimenet, Android USB-meghajtó | Rust |
| [`installer/`](installer/) | a Windows-telepítő és csomagoló | Rust |
| [`api/`](api/) | az API leírása (OpenAPI) | |
| [`deploy/`](deploy/) | docker compose, példa konfiguráció | Docker |
| [`design/`](design/) | arculati csomag és design tokenek | |
| [`docs/`](docs/) | döntések, kiadás menete | |
| [`site/`](site/) | a bemutatkozó weboldal (GitHub Pages) | HTML, CSS, JS |
| [`tools/`](tools/) | fejlesztői eszközök (pl. token generátor) | Python |

## Fejlesztőknek

- **Kiadás menete** (mindhárom rész): [`docs/kiadas.md`](docs/kiadas.md).
- **Döntések**: [`docs/dontesek.md`](docs/dontesek.md).
- **Design tokenek**: a színek, betűk, térközök egyetlen forrása a
  [`design/tokens/vela.tokens.json`](design/tokens/vela.tokens.json). Módosítás után
  `python tools/tokens/generate.py` (ellenőrzés: `--check`).
- **Windows-telepítő**: `.\scripts\windows-telepito.ps1` → `dist\Vela-Setup-<verzió>.exe` és
  `.sha256`. A nyilvános kiadás ASIO nélkül készül (az ASIO SDK licence miatt).

## Jogi megjegyzés

Minden jog fenntartva. A kód és az arculat (név, logó, ikonok) nem használható fel engedély nélkül.
A felhasznált külső könyvtárak a saját licencük alá tartoznak.
