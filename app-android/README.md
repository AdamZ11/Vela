# Vela Androidra

Flutter app, Android 10+ (API 29). A hangot a közös Rust motor (`engine/`) adja a
[`vela_engine`](../packages/vela_engine/) csomagon át; a logika a Windows-apppal közös
[`vela_core`](../packages/vela_core/), a kinézet a [`vela_ui`](../packages/vela_ui/).

## Állapot

Első használható változat, a jóváhagyott terv szerint (`design/tervek/appok-1.0.html`,
B – Borítófény: színes fényfoltok a háttérben, üvegpanelek, alsó menü három füllel):

- **Indítás:** a borítókból villódzó rács, amíg a kezdőlap betölt; a mentett belépéssel rögtön a
  zenetár jön (szerver nélkül is, hibasávval).
- **Belépés:** a hálózaton talált szerverek (mDNS, a keresés idejére Wi-Fi multicast-zárral), vagy
  kézzel megadott cím; felhasználónév, jelszó, a hibák a mezők alatt. **Belépés QR-kóddal:** a
  Windows app (vagy az admin) „Másik eszköz párosítása” kódját beolvasva jelszó nélkül; a kód kézzel
  is beírható. Kötelező jelszócsere, ha az admin így hozta létre a fiókot.
- **Kezdőlap:** köszönés, „Folytasd” kártya (onnan, ahol abbamaradt), nemrég hozzáadva, nemrég
  játszott.
- **Keresés:** gépelés közben; legjobb találat, dalok, albumok, előadók; legutóbbi keresések;
  böngészés minőség szerint (Hi-Res, DSD, CD-minőség, Veszteséges).
- **Zenetár:** Albumok (két oszlopos rács vagy lista, rendezés), Előadók, Dalok, Mappák, Listák (új
  lista, Kedvenc dalok, saját listák). Album-, előadó-, lista- és mappaoldal Lejátszás és Keverés
  gombbal.
- **Hosszú nyomás** (vagy „⋯”) számon, albumon, mappán, listán: lejátszás következőként, hozzáadás
  a sorhoz, hozzáadás listához (pipákkal, új lista is), kedvenc, ugrás az előadóhoz,
  fájlinformáció; listán eltávolítás (visszavonható).
- **Lejátszás:** mini lejátszó a menü fölött (koppintás vagy felfelé húzás: Most szól). A Most szól
  elmosott borítóval, tekerősávval, a minőséggel („DSD128 · bit-perfect”, „FLAC 16/48 ·
  átkódolva”), alul a kimenet. A **jelút** lapon forrás → (átkódolás) → lejátszó → átvitel →
  kimenet. A **lejátszási sor** alsó lapon: Sorrendben/Véletlen, fogantyúval rendezhető, elhúzva
  törölhető (visszavonható).
- **Rendszer:** értesítés és zárolt képernyő vezérlőkkel, fejhallgató- és Bluetooth-gombok; hívásnál
  vagy más app hangjánál szünet (utána folytatja), a fejhallgató kihúzásakor szünet.
- **Minőség:** Wi-Fi-n alapból az eredeti fájl (bit-perfect), mobilneten alapból FLAC 16/48;
  mindkettő állítható (Eredeti, FLAC 16/48, Opus 256, Opus 128). Az átkódolt folyam is tekerhető.
- **Bit-perfect USB DAC:** Android 14-től a motor kizárólagosan, változatlan formátumban küldi a
  DAC-nak; a beállításokban kikapcsolható (akkor a rendszer keverője szól). Régebbi Androidon a
  keverőn át szól, ezt a jelút jelzi.
- **Beállítások:** bit-perfect USB, minőség Wi-Fi-n és mobilneten, szerver és fiók, jelszócsere,
  Windows gép beléptetése QR-kóddal (a gép nevét jóváhagyás előtt mutatja), kijelentkezés.

A token az Android kulcstárolójával titkosítva tárolódik. Még nincs: offline letöltés, Connect
távirányító, ismétlés, lista átrendezése húzással (a Windows-appban megvan).

## Fordítás

Kell hozzá: Flutter 3.50+, Android SDK (compileSdk 36) és NDK 28.2, Rust a
`aarch64-linux-android` és `x86_64-linux-android` célokkal:

```powershell
rustup target add aarch64-linux-android x86_64-linux-android
cd app-android
flutter build apk --debug --target-platform android-arm64,android-x64
```

Telefonra a kiadási változat való: a debug buildben a Rust-motor optimalizálatlan, nagy
felbontású anyagnál akadozhat.

```powershell
flutter build apk --release --target-platform android-arm64
```

A Rust-motort a Flutter build fordítja (cargokit). A kiadási aláírókulcs a kiadási lépésben jön;
addig a debug kulccsal készül. A `VelaUsbAudio` osztályt csak a Rust hívja (JNI), ezért a
`packages/vela_engine/android/proguard-rules.pro` védi a kiadási build kódzsugorításától.

## Teszt

```powershell
cd app-android
flutter test
```

A widget-tesztek hamis szerverrel és hamis motorral futnak (`package:vela_core/testing.dart`).
