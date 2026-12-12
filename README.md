# Vela

Saját üzemeltetésű, audiofil zenelejátszó rendszer a saját, túlnyomórészt veszteségmentes
zenetárhoz (FLAC, ALAC, AIFF, MKA, DSF/DFF) és videoklipekhez.

- **Szerver** – Linuxon, Dockerben fut; szkennel, elemez, streamel. A webes felület csak admin.
- **Windows app** – lejátszás bit-perfect módon (WASAPI kizárólagos, ASIO, natív DSD).
- **Android app** – lejátszás, offline letöltés, távirányító (Connect).

> A szerver, a Windows app és az Android app ebben a repóban, de külön projektként készül.
> A közös részek (hangmotor, design tokenek, API-leírás) egy helyen vannak, mindhárom onnan használja.

## Mappaszerkezet

| Mappa | Tartalom | Technológia |
|---|---|---|
| [`server/`](server/) | a Vela-szerver | Rust (axum), PostgreSQL + pgvector |
| [`analyzer/`](analyzer/) | helyi zeneelemző worker (BPM, hangnem, hangulat, hasonlóság) | Python, Essentia |
| [`admin-web/`](admin-web/) | webes admin felület | React, Vite, TypeScript |
| [`app-windows/`](app-windows/) | Windows lejátszó app | Flutter |
| [`app-android/`](app-android/) | Android lejátszó app | Flutter |
| [`packages/`](packages/) | a két app közös Flutter-csomagjai (felület, API-kliens, hangmotor-kötés, közös mag) | Flutter / Dart |
| [`engine/`](engine/) | közös hangmotor: dekódolás, DSP, bit-perfect kimenet | Rust |
| [`api/`](api/) | az API leírása (OpenAPI) | |
| [`deploy/`](deploy/) | docker-compose, példa konfiguráció | Docker |
| [`design/`](design/) | arculati csomag és design tokenek | |
| [`docs/`](docs/) | döntések, architektúra | |
| [`tools/`](tools/) | fejlesztői eszközök (pl. token generátor) | Python |

## Design tokenek

A színek, betűk, térközök és animációs értékek egyetlen forrása a
[`design/tokens/vela.tokens.json`](design/tokens/vela.tokens.json). Módosítás után:

```sh
python tools/tokens/generate.py           # CSS (admin) és Dart (appok) generálása
python tools/tokens/generate.py --check   # ellenőrzés (ezt futtatja a CI is)
python -m unittest discover -s tools/tokens
```

## Windows-telepítő és frissítés

A Windows app egyetlen `.exe` telepítővel kerül fel (rendszergazda nélkül, a
`%LOCALAPPDATA%\Programs\Vela` mappába), és a GitHub-kiadásokból frissül. Összeállítás
(kell hozzá `flutter` és `cargo` a PATH-on; a nyilvános kiadás ASIO nélkül készül):

```powershell
.\scripts\windows-telepito.ps1    # → dist\Vela-Setup-<verzió>.exe és .sha256
```

Próbatelepítés parancsikon és bejegyzés nélkül:
`dist\Vela-Setup-<verzió>.exe --rendszer-nelkul --hely D:\Teszt\Vela`. A kiadás menete:
[`docs/kiadas.md`](docs/kiadas.md).

## Döntések

A technológiai és termékdöntések: [`docs/dontesek.md`](docs/dontesek.md).

## Jogi megjegyzés

Minden jog fenntartva. A kód és az arculat (név, logó, ikonok) nem használható fel engedély nélkül.
A felhasznált külső könyvtárak a saját licencük alá tartoznak.
