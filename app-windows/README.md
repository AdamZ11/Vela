# Vela Windowsra

Flutter app; a hangot a közös Rust motor (`engine/`) adja, a [`vela_engine`](../packages/vela_engine/)
csomagon keresztül. Tervezett rendszerintegráció: médiavezérlők (SMTC), tálca-előnézet gombjai,
mini lejátszó ablak, globális gyorsbillentyűk.

## Állapot

Az app a Vela-szerverről játszik (a jóváhagyott terv: `design/tervek/appok-1.0.html`):

- **Indítás:** a borítókból villódzó rács (X3), amíg a kezdőlap betölt; a mentett belépéssel
  rögtön a zenetár jön, a szerver nélkül is (offline jelzéssel).
- **Belépés:** a hálózaton talált szerverek (mDNS), vagy kézzel megadott cím; felhasználónév és
  jelszó, „Maradjak bejelentkezve”; a hibák a mezők alatt. **Párosítás QR-kóddal:** a telefon
  (bejelentkezve) beolvassa és jóváhagyja, a gép jelszó nélkül belép. Kötelező jelszócsere, ha az
  admin így hozta létre a fiókot.
- **Zenetár:** kezdőlap (folytatás, nemrég hozzáadva, nemrég játszott, minőségszűrő), keresés
  (lenyíló találatok gépelés közben, teljes találati oldal), albumok (rács vagy lista, rendezés,
  szűrés, előadó szerint), album (számok, lemezek, verziók, fájlinformáció), dalok, **előadók**
  (kerek képek, kezdőbetű szerinti ugrás; az előadó oldala a számaival és albumaival), **mappák**
  (a figyelt mappák, almappák számmal, minőséggel, mérettel; egy mappa egészben lejátszható).
- **Listák:** a „Kedvenc dalok” (a szívvel jelöltek) és a saját listák az oldalsávban és a Listák
  oldalon (borítómozaik); új lista (foglalt névnél a mező alatt jelez), átnevezés, törlés
  megerősítéssel; a lista oldalán húzással rendezhető, a jobb kattintással eltávolított szám
  visszavonható.
- **Jobb kattintás** számon, albumon, előadón, mappán, listán: lejátszás, lejátszás következőként,
  hozzáadás a sorhoz (Q), hozzáadás listához (új lista is), kedvenc (L), ugrás az előadóhoz,
  fájlinformáció (I).
- **Lejátszás:** a lejátszósáv mindig látszik; a „Most szól” felcsúszik (Esc vagy lefelé nyíl zárja):
  a borító mögül kicsúszó, lejátszás közben forgó lemez (szünetben megáll, számváltáskor visszacsúszik),
  alatta üveg vezérlősáv. A zöld bit-perfect jelre a **jelút** nyílik fel. A **lejátszási sor**
  lebegő panelen: húzással rendezhető, Del-lel törölhető (visszavonható), keverhető (kikapcsolva
  visszaáll az eredeti sorrend), üríthető; a módosítás nem szakítja meg a szóló számot.
  A számok streamként jönnek, hézagmentesen, a token a motor kéréseiben megy. Otthon mindig az
  eredeti fájl szól (bit-perfect); távoli elérésnél választható FLAC 16/48 vagy Opus 256.
  A meghallgatást (30 mp, vagy a szám fele) jelenti a szervernek.
- **Beállítások:** mód (WASAPI kizárólagos vagy ASIO), kimeneti eszköz vagy ASIO-meghajtó, ASIO-n a
  DSD módja (natív vagy DoP), a DAC megtartása szünetben, minőség távoli eléréskor; szerver,
  fiók, jelszócsere, bejelentkezett eszközök (kijelentkeztethetők), telefon párosítása, másik eszköz
  jóváhagyása, kijelentkezés.
- **Kapcsolat:** ha a szerver nem érhető el, 10 mp után sáv jelzi, az app 5 mp-enként újrapróbál; a már
  betöltött szám szól tovább. A visszavont belépés a belépőképernyőre visz.
- **Billentyűk:** Szóköz lejátszás/szünet, Ctrl + ← / → előző / következő, Ctrl + F vagy Ctrl + K
  keresés, Alt + ← / → és az egér oldalsó gombjai vissza / előre, médiabillentyűk.

A token a Windows saját titkosításával (DPAPI, a felhasználói fiókhoz kötve) tárolódik. Még nincs:
ismétlés, több elem kijelölése egyszerre, hangerő az appban (a hangerő a DAC-on marad).

A helyi fájlok lejátszása (a „Most szól” megnyitás menüjéből) továbbra is megmaradt.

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

ASIO-val (natív DSD) akkor fordul, ha a `VELA_ASIO_SDK` a Steinberg ASIO SDK mappájára mutat
(részletek: [`engine/README.md`](../engine/README.md#asio)):

```powershell
$env:VELA_ASIO_SDK = "D:\Dev\asiosdk"
flutter build windows --release
```

Nélküle a Beállításokban nincs ASIO mód.

## Tesztek

```powershell
flutter test
```

A tesztek álmotorral és álszerverrel futnak (hang és hálózat nélkül): a munkamenet mentését és
visszavonását, a belépés és a párosítás képernyőit, a kezdőlapot, az album lejátszását a szerverről
(stream-címek, token, minőség), a meghallgatás jelentését, a „Most szól” tartalmát, a vezérlést, a
tekerést, a hibaüzeneteket, az eszközváltást és az ASIO-beállításokat ellenőrzik.
