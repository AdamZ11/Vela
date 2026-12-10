# Vela hangmotor

Rust, a Windows és az Android app közös hangmotorja: dekódolás (FLAC, ALAC, AIFF, WAV, MKA,
DSF/DFF), hézagmentes lejátszás, ReplayGain, 10 sávos EQ (64 bites), Automix-keverés,
DSD → PCM, DoP, kimenetek (WASAPI, ASIO, Android).

## Állapot: első prototípus

Kész: bit-pontos PCM-dekódolás (FLAC, WAV, AIFF, ALAC, MKA), DSF és DFF olvasó, DoP,
veszteségmentes csomagolás az eszköz formátumába, bit-perfect értékelő, WASAPI kizárólagos
kimenet (Windows). Még nincs: ASIO (natív DSD), hézagmentes váltás, EQ, ReplayGain, Automix,
Android kimenet.

```text
engine/
  vela-engine/       a motor (könyvtár)
  vela-engine-cli/   parancssori tesztelő (`vela-engine.exe`)
```

## Parancssori tesztelő

```powershell
cargo run -p vela-engine-cli -- devices
cargo run -p vela-engine-cli -- caps --device BTR17
cargo run -p vela-engine-cli -- probe D:\VelaTeszt\album\01.flac
cargo run -p vela-engine-cli -- verify D:\VelaTeszt\album\01.flac
cargo run -p vela-engine-cli -- play D:\VelaTeszt\album\01.flac --device BTR17 --seconds 10
```

- `verify`: végigdekódolja a fájlt, és FLAC-nál összeveti a fejlécbe ágyazott MD5-tel. Ha egyezik,
  a dekódolás bit-pontos.
- `play`: kizárólagos módban játszik le; nem mintavételez át, és nem csökkent bitmélységet. Ha a
  DAC nem fogadja el a fájl formátumát, hibát ad. A végén kiírja a jelút állapotát
  („Bit-perfect”, vagy hogy miért nem az).
- DSF/DFF: DoP-ként megy ki (DSD64 → 176,4 kHz, DSD128 → 352,8 kHz, DSD256 → 705,6 kHz). Csak olyan
  DAC-on próbáld, amelyik ismeri a DoP-t: amelyik nem, az hangos zajként szólaltatja meg.

## Tesztek

```powershell
cargo test -p vela-engine
```

A tesztek maguk állítják elő a hangfájlokat (FLAC a `flacenc`-kel, WAV, DSF és DFF kézzel), így
nincs szükség tesztzenékre a repóban.
