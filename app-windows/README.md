# Vela Windowsra

Flutter app; a hangot a közös Rust motor (`engine/`) adja, a [`vela_engine`](../packages/vela_engine/)
csomagon keresztül. Tervezett rendszerintegráció: médiavezérlők (SMTC), tálca-előnézet gombjai,
mini lejátszó ablak, globális gyorsbillentyűk.

## Állapot

Az első változat a **„Most szól”** képernyő (képernyőterv: `windows-app-03-most-szol-jelut`),
helyi fájlokkal, amíg a szerver nincs kész:

- fájlok vagy mappák megnyitása gombbal vagy behúzással (FLAC, ALAC, WAV, AIFF, DSF, DFF)
- borító, cím, előadó, formátumcímkék, a háttér a borító színéből
- jelút panel: forrás → lejátszó → átvitel → kimenet, a bit-perfect állapottal
- folyamatjelző (kattintással, húzással teker), lejátszás/szünet, előző, következő
- „Következik” (a sor, kattintásra ugrik) és „Fájl és jelút” fül
- kimeneti eszköz választása, a DAC megtartása szünetben (azonnal / 30 mp / 5 perc / mindig)
- billentyűk: Szóköz lejátszás/szünet, ← / → 10 mp, Ctrl + ← / → előző / következő, Ctrl + O megnyitás

A keverés, az ismétlés, a dalszöveg és a közreműködők a szerverrel és a későbbi motorfunkciókkal jönnek.

## Futtatás

Kell hozzá: Flutter 3.50+, Rust (rustup), Visual Studio Build Tools a C++ fordítóval és a
**Windows Fejlesztői mód** (Gépház → Rendszer → Fejlesztőknek).

```powershell
cd app-windows
flutter run -d windows
```

Kiadási build (a Rust motor is optimalizálva fordul):

```powershell
flutter build windows --release
```

Az eredmény: `build\windows\x64\runner\Release\vela.exe`.

## Tesztek

```powershell
flutter test
```

A tesztek álmotorral futnak (hang nélkül): a képernyő tartalmát, a vezérlést, a tekerést, a
hibaüzeneteket és az eszközváltást ellenőrzik.
