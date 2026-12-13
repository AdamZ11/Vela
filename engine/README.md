# Vela hangmotor

Rust, a Windows és az Android app közös hangmotorja: dekódolás (FLAC, ALAC, AIFF, WAV, MKA,
DSF/DFF), hézagmentes lejátszás, ReplayGain, 10 sávos EQ (64 bites), Automix-keverés,
DSD → PCM, DoP, kimenetek (WASAPI, ASIO, Android).

## Állapot

Kész:
- bit-pontos PCM-dekódolás: FLAC, WAV, AIFF, ALAC, MKA (a FLAC fájl végi ID3v1/APE címkéit is kezeli)
- DSF és DFF olvasó, DoP
- veszteségmentes csomagolás az eszköz formátumába
- bit-perfect értékelő
- WASAPI kizárólagos kimenet (Windows)
- ASIO-kimenet (Windows), **natív DSD**-vel; csak ha a fordításkor megvan az ASIO SDK (lásd lent)
- **Android-kimenet** (AAudio, lásd lent): bit-perfect USB DAC Android 14-től, egyébként a rendszer
  keverőjén át
- **DSD → PCM** átalakítás (két lépcsős decimáló szűrő, 88,2 / 96 kHz, 24 bit), ahol a DSD nem jut át
  változatlanul
- **lejátszó**:
  - lejátszási sor, lejátszás/szünet, mintapontos tekerés, következő/előző
  - hézagmentes váltás az azonos formátumú számok között
  - formátumváltáskor újranyitja a kimenetet
  - szünetben beállítható ideig tartja meg a DAC-ot
  - eseményeket küld a felületnek (a tekerés külön esemény, nem új szám)
  - kézi átmeneteknél (tekerés, ugrás, szünet) 10 ms-os halkítás, hogy ne kattanjon
  - **Automix**: a felület által megadott átmeneteknél egyenletes teljesítményű keverés; ha kell,
    saját WSOLA-tempóillesztéssel (legfeljebb 6,5%, a hangmagasság nem változik). Csak azonos
    kimeneti formátumú számok között; az átmenet idején a jelút „Automix · PCM”, utána a bejövő
    szám bájtra pontosan, bit-perfect szól tovább
- címkék és borító a helyi fájlokból (FLAC, M4A, WAV, AIFF, DSF, DFF; ha nincs beágyazott borító, a mappa képe):
  cím, előadók, album, sorszámok, év, műfaj, kiadó, katalógusszám, MusicBrainz-kiadásazonosító.
  A `read_embedded` csak a fájlban lévő adatokat adja (a szerver maga keres borítót a mappában)
- **a szerverről:** HTTP-forrás tokennel; az eredeti fájl blokkonként, Range-kérésekkel töltődik
  (tekerés bárhová), a szerver átkódolt folyama (mobilnet, távoli elérés) sorban jön, tekeréskor
  a motor újrakéri a kért ponttól (`start`), a hosszt a szerver fejléce adja
- **Opus** (Ogg) dekódolás a mobilnetes folyamhoz (`symphonia-opus`, tisztán Rust, MPL-2.0): a
  veszteséges kodekek 24 bites PCM-ként mennek tovább, az Ogg előtöltése (pre-skip) levágva
- Dart-kötés a Flutter appoknak: [`packages/vela_engine`](../packages/vela_engine/)

Még nincs: EQ, ReplayGain.

```text
engine/
  vela-engine/       a motor (könyvtár)
    src/player/      lejátszó: dekódoló szál (előre dekódol) + kimeneti szál (DAC)
    src/output/      kimenetek: WASAPI, ASIO, AAudio (Android), memória (tesztekhez), feeder (szám → eszközformátum)
    asio/            vékony C-felület az ASIO SDK fölé (az SDK maga nincs a repóban)
  vela-engine-cli/   parancssori tesztelő (`vela-engine.exe`)
```

## Parancssori tesztelő

```powershell
cargo run --release -p vela-engine-cli -- devices
cargo run --release -p vela-engine-cli -- caps --device BTR17
cargo run --release -p vela-engine-cli -- probe E:\Zenetár\album\01.flac
cargo run --release -p vela-engine-cli -- tags E:\Zenetár\album
cargo run --release -p vela-engine-cli -- verify E:\Zenetár
cargo run --release -p vela-engine-cli -- play E:\Zenetár\album --device BTR17
cargo run --release -p vela-engine-cli -- caps --device "asio:FiiO ASIO Driver"
cargo run --release -p vela-engine-cli -- play E:\Zenetár\album --device "asio:FiiO ASIO Driver"
```

- `verify`: fájlokat vagy egész mappát dekódol végig, és FLAC-nál összeveti a fejlécbe ágyazott MD5-tel. Ha egyezik, a dekódolás bit-pontos.
- `play`: fájlokat és/vagy mappákat játszik le kizárólagos módban. Nem mintavételez át, és nem csökkent bitmélységet. Minden számnál kiírja a kimenet formátumát és a jelút állapotát.
  - Lejátszás közben ezek a parancsok írhatók be (Enter):

    | parancs | hatás |
    |---|---|
    | `p` vagy üres sor | szünet / folytatás |
    | `n` / `b` | következő / előző szám (ha 3 mp-nél tovább jár, az előző a szám elejére ugrik) |
    | `+10` / `-10` | tekerés másodpercben |
    | `s 1:23` | ugrás a számon belül |
    | `j 3` | ugrás a 3. számra |
    | `l` | a sor kiírása |
    | `x` | leállítás |
    | `q` | kilépés |

  - `--hold 30`: szünetben ennyi mp-ig tartja meg a DAC-ot (0 = azonnal elengedi, -1 = mindig tartja).
- DSF/DFF: WASAPI-n DoP-ként megy ki (DSD64 → 176,4 kHz, DSD128 → 352,8 kHz, DSD256 → 705,6 kHz). Csak olyan DAC-on próbáld, amelyik ismeri a DoP-t: amelyik nem, az hangos zajként szólaltatja meg.
- `asio:<meghajtó neve>` eszköz: ASIO-n szól. A DSD natívan megy, ha a meghajtó tudja az adott rátát (`--dop`: mégis DoP-pal). A `caps` ilyenkor a meghajtó képességeit írja ki; betölti a meghajtót, de nem indít lejátszást.

## ASIO

A Steinberg ASIO SDK licence nem engedi, hogy a repóba kerüljön, ezért a build csak akkor fordítja
be az ASIO-t, ha a `VELA_ASIO_SDK` környezeti változó a gépen lévő SDK mappájára mutat:

1. Töltsd le az SDK-t: <https://www.steinberg.net/asiosdk> (a letöltéskor el kell fogadni a licencét).
2. Csomagold ki egy repón kívüli mappába, pl. `D:\Dev\asiosdk`.
3. Fordításkor (a motor, a parancssori tesztelő és a Flutter app is):

   ```powershell
   $env:VELA_ASIO_SDK = "D:\Dev\asiosdk"
   cargo build --release -p vela-engine-cli
   ```

Kell hozzá a Visual Studio Build Tools C++ fordítója (a `cc` crate ezt keresi meg). Az SDK nélkül
minden más ugyanúgy működik, csak nincs ASIO-eszköz.

Működése: az ASIO visszahívásos, a meghajtó saját szála kéri a következő félpuffert, csatornánként
külön. A lejátszó egy zármentes gyűrűpufferbe ír összefésült kereteket, a visszahívás innen olvas,
szétválogatja a csatornákat, és ha nincs elég adat, csenddel tölt (PCM-nél 0, DSD-nél `0x69`, DoP-nál
a jelölők folytatásával). Az ASIO-hívások egyetlen saját szálon futnak. Csak egész számos
mintatípusok (16, 24, 32 bit) és a DSD-típusok támogatottak, mert a lebegőpontosakkal nem lehetne
bit-perfect lejátszást garantálni.

## Android

Az Android-kimenet AAudio, saját vékony FFI-vel (`src/output/aaudio.rs`, csak az API 26–28
függvényei, így Android 10-en is betölt). Két út:

- **Bit-perfect USB DAC (Android 14-től):** ha a csatlakoztatott DAC a szám formátumát bit-perfect
  módon fogadja, a rendszer erre a formátumra áll (`AudioManager.setPreferredMixerAttributes`,
  `MIXER_BEHAVIOR_BIT_PERFECT`), és a folyam változatlanul megy ki; a DSD DoP-ként. A Java-oldal a
  [`vela_engine`](../packages/vela_engine/) csomag `VelaUsbAudio` osztálya, a motor JNI-n át hívja.
  Ilyenkor a többi app hangja nem szól.
- **A rendszer keverőjén át** minden más esetben (nincs USB DAC, régebbi Android, vagy a beállításban
  kikapcsolva): a rendszer átmintavételezhet, a jelút „Megosztott mód”-ot mutat. A DSD PCM-mé alakul
  (88,2 vagy 96 kHz, 24 bit); Android 10–11-en a keverő csak 16 bitet fogad, ilyenkor ditherrel csökken.

Fordításhoz az Android NDK kell (a Flutter alapértelmezettje, jelenleg 28.2); a Rust-részt a Flutter
build fordítja (cargokit). Kézi ellenőrzés:

```powershell
$t = "$env:LOCALAPPDATA\Android\Sdk\ndk\28.2.13676358\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:CC_aarch64_linux_android = "$t\aarch64-linux-android29-clang.cmd"
$env:AR_aarch64_linux_android = "$t\llvm-ar.exe"
cargo clippy -p vela-engine -p vela_engine_bridge --target aarch64-linux-android -- -D warnings
```

## Tesztek

```powershell
cargo test -p vela-engine
```

A tesztek maguk állítják elő a hangfájlokat (FLAC a `flacenc`-kel, WAV, DSF és DFF kézzel), így
nincs szükség tesztzenékre a repóban.
