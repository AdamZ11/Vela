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
- **lejátszó**:
  - lejátszási sor, lejátszás/szünet, mintapontos tekerés, következő/előző
  - hézagmentes váltás az azonos formátumú számok között
  - formátumváltáskor újranyitja a kimenetet
  - szünetben beállítható ideig tartja meg a DAC-ot
  - eseményeket küld a felületnek (a tekerés külön esemény, nem új szám)
  - kézi átmeneteknél (tekerés, ugrás, szünet) 10 ms-os halkítás, hogy ne kattanjon
- címkék és borító a helyi fájlokból (FLAC, M4A, WAV, AIFF, DSF, DFF; ha nincs beágyazott borító, a mappa képe):
  cím, előadók, album, sorszámok, év, műfaj, kiadó, katalógusszám, MusicBrainz-kiadásazonosító.
  A `read_embedded` csak a fájlban lévő adatokat adja (a szerver maga keres borítót a mappában)
- Dart-kötés a Flutter appoknak: [`packages/vela_engine`](../packages/vela_engine/)

Még nincs: ASIO (natív DSD), EQ, ReplayGain, Automix, Android-kimenet.

```text
engine/
  vela-engine/       a motor (könyvtár)
    src/player/      lejátszó: dekódoló szál (előre dekódol) + kimeneti szál (DAC)
    src/output/      kimenetek: WASAPI, memória (tesztekhez), feeder (szám → eszközformátum)
  vela-engine-cli/   parancssori tesztelő (`vela-engine.exe`)
```

## Parancssori tesztelő

```powershell
cargo run --release -p vela-engine-cli -- devices
cargo run --release -p vela-engine-cli -- caps --device BTR17
cargo run --release -p vela-engine-cli -- probe D:\Zene\album\01.flac
cargo run --release -p vela-engine-cli -- tags D:\Zene\album
cargo run --release -p vela-engine-cli -- verify D:\Zene
cargo run --release -p vela-engine-cli -- play D:\Zene\album --device BTR17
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
- DSF/DFF: DoP-ként megy ki (DSD64 → 176,4 kHz, DSD128 → 352,8 kHz, DSD256 → 705,6 kHz). Csak olyan DAC-on próbáld, amelyik ismeri a DoP-t: amelyik nem, az hangos zajként szólaltatja meg.

## Tesztek

```powershell
cargo test -p vela-engine
```

A tesztek maguk állítják elő a hangfájlokat (FLAC a `flacenc`-kel, WAV, DSF és DFF kézzel), így
nincs szükség tesztzenékre a repóban.
