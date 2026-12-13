# Döntési napló

Itt van minden olyan döntés, ami a kódból nem derül ki. Új döntésnél új sort írunk; régit nem
törlünk, hanem „felülírva: …” megjegyzéssel jelöljük.

## 2026. december 10. – Alapok

### Platformok és felépítés

| Téma | Döntés | Indoklás |
|---|---|---|
| Repó | Monorepo; a szerver, a Windows app és az Android app külön projekt, saját mappában | egy helyen a közös kód (motor, tokenek, API), mégis külön buildelhető |
| Lejátszó felület | **Flutter**, a két app közös csomagokkal (`packages/`) | egy felületi kód, azonos megjelenés és animáció mindkét platformon |
| Hangmotor | **Rust**, közös a két appban (`engine/`) | a hangminőség nem a felületen múlik; egy motor, natív sebesség |
| Windows hang | WASAPI kizárólagos + megosztott, **ASIO** (natív DSD), DoP tartalékként | audiofil DAC-okhoz a natív DSD-hez ASIO kell |
| Android | **Android 10+**; bit-perfect USB csak 14+ (rendszerszintű keverő-beállítás); saját USB-meghajtó **nincs** | a saját USB Audio Class meghajtó túl nagy munka és kockázat |
| iOS | **nem készül** | – |
| Szerver | **Rust (axum)**, Dockerben, Debian/Ubuntu | közös kód a motorral, kis bináris |
| Adatbázis | **PostgreSQL + pgvector**; keresés: unaccent + pg_trgm (*felülírva 12. 11.: az ékezeteket és az írásjeleket a szerver veszi le, lásd lent; a pg_trgm marad*) | hasonlósági keresés (ajánló, rádió), ékezet- és elgépelés-tűrő keresés |
| Zeneelemzés | külön Python-konténer, **Essentia**, CPU-n | BPM, ütemrács, hangnem (Camelot), hangulat, EBU R128, beágyazási vektor – helyben |
| Webes admin | **React + Vite + TypeScript** | a CSS tokenek közvetlenül használhatók |
| Távoli elérés | **csak VPN** (Tailscale / WireGuard) | a szerver nincs kitéve az internetre |
| Mobiladat | állítható: Eredeti · FLAC 16/48 · Opus 256 · Opus 128; alapból FLAC 16/48. Wi-Fin mindig az eredeti | |

### Környezet (a méretezéshez)

- Szerver: mini PC / NUC, GPU nélkül → az elemzés éjszaka, korlátozott magszámmal fut.
- Zenetár: 20–100 ezer dal, helyi lemezen **és** NAS-on (SMB/NFS) → a szkennelés nem
  támaszkodhat csak fájlrendszer-figyelésre, kell időzített / kézi szkennelés is.
- Felhasználók: 1–5.
- Teszt DAC: **FiiO BTR17** (USB: PCM és natív DSD; Bluetooth: LDAC). Bluetooth-kimenet soha
  nem bit-perfect – a jelút ezt pontosan jelzi.

### Termék

| Téma | Döntés |
|---|---|
| Szlogen | **nincs**; a leíró mondat marad: „A saját zenetárad, veszteség nélkül.” |
| Szintmérő vizualizáció | későbbi verzió (a motor kiadja majd a spektrumadatot) |
| Világos téma | **1.1**; a kód már téma-független tokenekkel készül |
| Videoklipek | az 1.0 végén, natív videónézettel (valódi HDR) |
| Extra az 1.0-ban | A/B verzióváltó (ugyanaz az album több minőségben) |
| Későbbre jegyezve | koncertfilm-fejezetek |
| Hiányzó képernyők | előbb megnézhető terv, jóváhagyás után kód |

### Munkamód és jog

- Git: minden lépés külön ágon, pull requestként; a tulajdonos nézi át és mergeli.
- A repó nyilvános, **licenc nélkül** (minden jog fenntartva). Ezért a repóba nem kerül
  GPL/AGPL kód és nem kerül be az ASIO SDK: ezek buildeléskor töltődnek le, saját használatra.
  (Érintett: Steinberg ASIO SDK, Essentia – AGPL, Rubber Band – GPL. A tempóillesztés
  könyvtárát az Automix fejlesztésekor választjuk ki.)

### Az arculati csomag ellentmondásai – feloldás

A csomag szerint a `Vela-arculati-alapok-es-design-rendszer.txt` az irányadó; ennek megfelelően:

1. **Mozgás:** a tokenfájl értékei érvényesek (120 / 200 / 280 / 320 ms, rugó
   `cubic-bezier(0.3, 1.15, 0.6, 1)`). A funkcióspecifikáció régebbi számai (140 / 220 / 320 /
   380 ms, erős rugó, hoverre 1,02-es nagyítás) helyett ezek. Az okos keverés ikonjának
   „0 → 1,2 → 1” csillanása helyett „0 → 1” a rugóval.
2. **Tipográfia:** a stílusonkénti betűköz és sormagasság a design rendszer 4.3 táblázatából
   (H1 −1,0 px, H2 −0,6 px stb.); a régi tokenfájl −0,8 px-es H1 értéke elavult.
3. **Hiányzó tokenek pótolva** a leírásokból: hullámforma szürke (#3F3F46), lejátszófej,
   sötétítés (45%), félig átlátszó panel (60%), árnyékok, ikonméretek, elrendezési méretek,
   „veszteséges” minőségszín (a halvány szövegszín).
4. **Világos téma feltételezései** (a csomag nem adta meg, 1.1-ben ellenőrizni): oldalsáv =
   alap háttér, hullámforma szürke #D4D4D8, panel fehér 60%.

## 2026. december 11. – Flutter-híd és az első Windows-app

| Téma | Döntés | Indoklás |
|---|---|---|
| Állapotkezelés (Flutter) | **Riverpod** | elterjedt, jól tesztelhető; a motor eseményfolyama egyszerűen beköthető; a két app közösen használja |
| Rust ↔ Dart | **flutter_rust_bridge 2.13** + Cargokit, a `packages/vela_engine` csomagban | a Rust a Flutter buildjével együtt fordul (Windows: CMake, Android: Gradle) |
| Az első Windows-app | a **„Most szól” képernyő** (képernyőterv: Windows app 03), helyi fájlokkal | a szerver még nincs; a motor így a valódi felületről próbálható ki |
| Címkék, borító | a motor olvassa a helyi fájlokból (lofty, MIT/Apache); ha nincs beágyazott borító, a mappa `cover.jpg` / `folder.jpg` képe | a teszt valósághű; szerveres lejátszásnál ezt a szerver adja |
| Tekerés eseménye | külön `Seeked` esemény; a `TrackStarted` csak valódi számváltáskor jön | a felület ne kezelje új számként a tekerést |
| Kézi átmenetek | tekerés, ugrás, szünet, leállítás: 10 ms le- és felhalkítás (állítható, 0 = ki) | a nyers vágás a BTR17-en megakadásként hallatszott; a folyamatos és a hézagmentes lejátszás bit-perfect marad |
| Design tokenek Dartban | a `packages/vela_ui/lib/src/vela_tokens.g.dart` fájlba generálódnak | a csomag csak a saját `lib/` mappájából importálhat |
| Material könyvtár | `package:material_ui` (a Flutter 3.50-től a `package:flutter/material.dart` elavult) | |

Fejlesztéshez Windowson be kell kapcsolni a **Fejlesztői módot** (Gépház → Rendszer →
Fejlesztőknek): a Flutter a bővítményeket szimbolikus linkekkel köti be.

## 2026. december 11. – Szerver alapjai

| Téma | Döntés | Indoklás |
|---|---|---|
| Adatbázis-elérés | **sqlx**, fordításkor ellenőrzött lekérdezésekkel; az offline lekérdezésadat (`server/.sqlx`) a repóban van | a hibás SQL fordítási hiba; a Docker-kép és a CI adatbázis nélkül fordul |
| Albumok és verziók | minden kiadásmappa egy **albumverzió**; az azonos című és előadójú albumokat a „Javításra vár” jelzi, egy kéréssel egy album verzióivá vonhatók össze (és szétválaszthatók) | az A/B váltáshoz egy albumon belül kellenek a verziók; az automatikus összevonás tévedhet (eltérő kiadás, remaster) |
| Az album adatai | a cím, az előadó, az év a legelső verzióé; a formátum és a borító a legjobb minőségűé (DSD > hi-res > CD, majd mintavétel, bitmélység) | stabil adatok összevonás után is; a listában a legjobb elérhető minőség látszik |
| Szövegkulcsok | a szerver képzi (Rust): kisbetű, ékezet és írásjel nélkül, az „&” „and” lesz; ezen fut a pg_trgm keresés és az azonosítás | az „AC/DC”, „AC-DC”, „ACDC” és az „Of Mice & Men” / „And” egy előadó legyen; a szkenner és a keresés ugyanazt a szabályt használja |
| Hitelesítés (átmeneti) | amíg nincs bejelentkezés, **admin token** (`Bearer`); a borítók nyilvánosak (*felülírva 12. 11.: felhasználói fiókok, lásd lent; a borítók nyilvánosak maradnak*) | a borító azonosítója a tartalom hash-e, nem kitalálható, és örökre gyorsítótárazható |
| Szkennelés | induláskor, naponta (04:00) és kérésre; mappánkénti ujjlenyomattal csak a változott mappákat olvassa újra; **fájlfigyelés még nincs** | NAS-on (SMB/NFS) a fájlfigyelés megbízhatatlan; a teljes újraolvasás így is gyors (1700 fájl ~15 s) |
| Törlés elleni védelem | elérhetetlen vagy gyanúsan üres zenemappánál a szkenner nem töröl | egy lecsatolt NAS ne ürítse ki a zenetárat |
| Formátumok | most csak veszteségmentes: FLAC, WAV, AIFF, ALAC/M4A, MKA, DSF, DFF; MP3/AAC később | a motor ezeket játssza le bit-pontosan |
| Borító a mappából | pontozott keresés: `cover` / `folder` / `front` / a cím a fájlnévben…, a `Covers` / `Artwork` / `Scans` almappákban is; hátlap, CD-kép, booklet kizárva | a letöltött albumok borítója sokféle néven és helyen van |
| Docker-kép | Debian 13 (trixie) slim, Rust 1.100, nem root felhasználó | a jelenlegi stabil Debian; kis kép |
| walkdir | a 2.5-ös ágon marad | a 3.0 friss átírás (néhány napos) |

## 2026. december 11. – Felhasználók és bejelentkezés

| Téma | Döntés | Indoklás |
|---|---|---|
| Munkamenet | eszközönként egy, visszavonható munkamenet véletlen tokennel (az adatbázisban csak a BLAKE3-hash-e); az appok `Bearer` tokenként, a webes admin **HttpOnly sütiként** kapja; JWT nincs | a visszavonáshoz úgyis adatbázis kell; a süti JavaScriptből nem lopható el |
| Lejárat | tétlenség után: web 30 nap, app 365 nap; a használat legfeljebb ötpercenként frissíti | a telefonos app hónapokig is bejelentkezve maradhat, a böngésző hamarabb kilép |
| Új felhasználó | **az admin hozza létre** ideiglenes jelszóval (megadja, vagy a szerver generál); az első belépéskor le kell cserélni; meghívó nincs | 1–5 felhasználó, mind ismerős: a meghívókód felesleges lépés |
| Szerepek | **admin** (mindent kezel) és **hallgató** (böngészik, lejátszik) | egyszerű; a finomabb jogok (pl. letöltés tiltása) később is hozzáadhatók |
| Első admin | ha nincs felhasználó, a szerver **egyszeri beállítókódot** ír a naplóba és az adatmappába; az admin token megszűnt | a hálózaton más nem foglalhatja el a szervert az első indításkor; nincs jelszó a `.env`-ben |
| Elfelejtett jelszó | az admin ad új ideiglenest, vagy a szerver gépén `vela-server reset-password <név>` | e-mail-küldés nincs, és nem is kell hozzá |
| Jelszavak | Argon2id (RustCrypto `argon2`, alapbeállítások), legalább 8 karakter, nem lehet a felhasználónév; bonyolultsági szabály nincs | a hossz többet ér a kötelező jeleknél |
| Próbálkozások | hibás jelszó: forrás + fiók szerint 10, forrásonként 30 hiba 15 percenként, utána 15 percig elutasítva | a jelszó ne legyen végigpróbálható; egy idegen ne zárhassa ki a felhasználót más gépről |
| CSRF | a süti `SameSite=Strict`; sütivel módosító kérés csak ugyanarról az oldalról (`Origin` = `Host`) | külön CSRF-token nélkül is védett |
| Önvédelem | magát senki nem tilthatja le, nem fokozhatja le, nem törölheti; az utolsó aktív admin nem szűnhet meg | ne lehessen kizárni minden admint |
| Hibaválaszok | az axum saját elutasításai (hibás JSON, rossz paraméter, rossz metódus) is a szokásos JSON-hibaformában jönnek | a kliensek egyféle hibát kezelnek |
| Postgres Dockerben | `init: true`, shell nélküli egészségellenőrzés hosszabb időkorláttal | a Postgres 18 az árván maradt `pg_isready` kilépését összeomlásnak vette, és újraindult |

## 2026. december 11. – Webes admin

| Téma | Döntés | Indoklás |
|---|---|---|
| Keret | React 19 + Vite + TypeScript, adatok: **TanStack Query**; útválasztó-könyvtár és UI-készlet nincs (kis saját útválasztó, saját CSS a design tokenekkel) | néhány oldal, kevés függőség; a tervek egyedi kinézetét egy UI-készlet csak akadályozná |
| Kiszolgálás | a Rust-szerver adja ugyanarról a címről, mint az API (`VELA_WEB_DIR`); a Docker-képbe külön Node-lépésben fordul | a `SameSite=Strict` süti és az eredet-ellenőrzés külön beállítás nélkül működik; egy kép, egy port |
| API-típusok | az `api/openapi.json`-ból generálva (openapi-typescript); a CI ellenőrzi, hogy naprakészek | a szerver és a felület ne csússzon el egymástól |
| Hallgató a weben | belépés után üzenetet kap (az appokban hallgathat), és a felület azonnal kilépteti | a webes felület csak adminoknak szól; a hallgató ne maradjon félig bent |
| Kétlépcsős belépés | később | előbb a meglévő funkciók |
| Felugró üzenetek | **„sziget”** fent középen, egyszerre egy; az időzítést a kör mutatja (rámutatva megáll); siker 5 s, info 6 s, figyelmeztetés 8 s, visszavonható művelet 10 s, a hiba bezárásig marad. A belépő oldalak szerverhibái is ide kerülnek | egy helyen, mindig ugyanúgy jelenik meg minden visszajelzés; a hibát ne lehessen elszalasztani |
| Mezőhibák | saját üzenet a böngészőé helyett („elnémuló hullám”), a fókusz az első hibás mezőre ugrik | a böngésző buboréka nyelvtől és böngészőtől függően más, és nem illik a felülethez |
| Animációk | csúszó menüjelölő, oldalváltás, lépcsőzetes beúszás, felpörgő számok, kinövő sávok, csillogó vázlat, élő szkennelés, gombok, ablakok, kártyák fénye, eltűnő kártyák és pörgő számlálók; **visszafogott tempó** (rövid, rugózás nélkül); a logó-hullám kimaradt | „jól animált” felület, ami nem lassítja a munkát; csökkentett mozgásnál minden azonnali |
| Node | fejlesztéshez Node 24 LTS (hordozható, a rendszer Node-jától függetlenül); `engines`: 22.12+ | a Vitest 5 a 22.12-t kéri (a Vite 8 a 20.19-et); a Docker-kép és a CI is a 24-est használja |

## 2026. december 11. – Szerver az appokhoz (első változat)

| Téma | Döntés | Indoklás |
|---|---|---|
| Párosítás | két irány: **kód a bejelentkezett eszközön** (QR, a másik eszköz beolvassa) és **kód az új eszközön** (a bejelentkezett eszköz jóváhagyja); 6 számjegy, 2 perc, egyszer használható; csak memóriában | a tervben mindkét képernyő szerepel (PC-ről a telefon beléptetése, telefonról a PC-é); újraindításkor elveszhet, ez 2 perces kódnál nem gond |
| Párosítás védelme | az új eszköz a kódon kívül egy titkot is kap, csak azzal kérdezheti le a munkamenetet; hibás kódokból forrásonként (beváltás) és fiókonként (jóváhagyás) korlátozott a próbálkozás; legfeljebb 500 élő kód, forrásonként 10 függő kérés | a 6 jegyű kód kitalálható lenne, ha korlátlanul lehetne próbálgatni; a titok miatt a jóváhagyott belépést más nem viheti el |
| Listák | felhasználónként, egyedi névvel (ékezet- és kisbetű-független), legfeljebb 10 000 szám; ugyanaz a szám többször is szerepelhet; a tételeknek saját azonosítójuk van (áthelyezés, törlés) | így viselkedik a legtöbb lejátszó; a névütközés a listaválasztóban zavaró lenne |
| Kedvencek | számok és albumok, felhasználónként; albumösszevonáskor átkerülnek az összevont albumra | a szív a terv minden listájában ott van; összevonáskor ne vesszen el |
| Előzmények | az app jelenti a lejátszást (`POST /api/plays`, ha a szám nagyrészt elhangzott), az eszköz neve a munkamenetből jön; a kezdőlap ebből számolja a „Folytatás” és a „Nemrég hallgatott” sort | egyszerű, és a később jövő ajánló is ebből tanulhat |
| Számlista | a „Dalok” nézet albumonként csak a legjobb verzió számait mutatja | összevont albumoknál egy szám ne szerepeljen kétszer |
| Mappaböngészés | a hallgatók is látják, de csak a figyelt mappákon belül, és csak a beolvasott hangfájlokat (a mappaszerkezet az adatbázisból jön, nem a lemezről) | a terv „Mappák” nézete; a szerver fájlrendszeréből semmi más ne látsszon |
| Átkódolás | **ffmpeg külön folyamatként** (saját, csak LGPL-es build: `tools/ffmpeg`); `flac` (16 bit, legfeljebb 48 kHz, a 44,1-es család 44,1-en marad, soxr + dither), `opus256`, `opus128`; DSD → PCM; egyszerre 4; nincs `Range`, tekerés `start`-tal | mobilnetre; otthon mindig az eredeti fájl megy bitre pontosan. Külön folyamatként nem kerül GPL-kód a szerverbe, és a forrásban sincs ffmpeg |
| Felismerés | mDNS (`_vela._tcp`, mdns-sd crate, MIT/Apache); Dockerben gazdagép-hálózattal (`compose.lan.yaml`); kikapcsolható (`VELA_MDNS=nem`) | a belépőképernyő magától megtalálja a szervert; a Docker hálózatából a csoportos címzés nem jut ki, ezért külön kiegészítő fájl |

## 2026. december 11. – A Windows-app a szerverrel

| Téma | Döntés | Indoklás |
|---|---|---|
| Lejátszás a szerverről | a **Rust motor maga tölti le** a számot (ureq, HTTP `Range`, 256 KiB-os blokkok, újrapróbálás, ideiglenes gyorsítótár-fájl); a következő számot előre letölti | a hézagmentes és a bit-perfect lejátszás ugyanúgy működik, mint helyi fájlnál; a Dart oldal csak címet ad át |
| Token az appban | a `Authorization: Bearer` fejlécben, a motor kéréseiben is; a lemezen a **Windows DPAPI**-val titkosítva (a felhasználói fiókhoz kötve), `dart:ffi`-n át | a `flutter_secure_storage` Windows-része ATL-t igényelne a fordításhoz; a DPAPI ugyanazt nyújtja, külső csomag nélkül |
| Szerver keresése | mDNS a Rust hídban (mdns-sd, MIT/Apache), 2,5 mp-ig keres | a szerver is ezt hirdeti; a Dart oldalon nincs megbízható többplatformos mDNS |
| Minőség | otthoni hálózaton (magáncímek, `.local`, pont nélküli gépnév) **mindig az eredeti fájl**; távolról a beállítás szerint (eredeti / FLAC 16/48 / Opus 256) | otthon a bit-perfect lejátszás a lényeg; a VPN-es eléréshez kell a kisebb sávszélesség |
| QR-kód tartalma | `vela://pair?code=…&server=…` (a gép kérése, a telefon hagyja jóvá) és `vela://login?code=…&server=…` (a gép kódja, a telefon lép be vele) | a telefon a kódból a szervert is tudja, nem kell kézzel beírnia |
| Meghallgatás jelentése | 30 mp után (rövid számnál a fele után), számonként egyszer | ennyi kell a „Folytatás” és a „Nemrég játszott” sorhoz, és nem jelent minden belekattintást |
| Kapcsolat elvesztése | 30 mp-enként ellenőriz; hiba után 5 mp-enként újrapróbál, 10 mp után sáv jelzi; a 401 a belépőképernyőre visz | a terv hibaállapotai; a lejátszás közben a letöltött rész szól tovább |
| Borítók | a lemezen gyorsítótárazva (a borító azonosítója a tartalmából jön, nem avul el); az indítóképernyő a legutóbbiakat mutatja | gyors indulás és görgetés, offline is van kép |

## 2026. december 11. – ASIO és natív DSD

| Téma | Döntés | Indoklás |
|---|---|---|
| ASIO SDK | a Steinberg ASIO SDK-t a **Steinberg-licenc** alapján használjuk (nem a GPLv3 alapján), és **nincs a repóban**: a build a `VELA_ASIO_SDK` mappából fordítja | a GPLv3 az egész appra kiterjedne; a Steinberg-licenc nem engedi az SDK továbbadását |
| Kötés | saját, vékony C-felület (`engine/vela-engine/asio/vela_asio.cpp`), a `cc` crate fordítja; nincs bindgen | a bindgenhez LLVM kellene; a felület kicsi, kézzel is átlátható |
| SDK nélkül | a motor és az app ugyanúgy fordul, csak nincs ASIO-eszköz | a CI-nak és más fejlesztőknek ne kelljen az SDK |
| Szálak | minden ASIO-hívás egy saját szálon (COM, STA); a lejátszó és a meghajtó között zármentes gyűrűpuffer, a visszahívás nem vár és nem foglal memóriát | egyszerre egy meghajtó lehet betöltve, és a meghajtók COM-objektumok; a valós idejű szál nem akadhat el |
| Mintatípusok | csak egész számos PCM (16, 24, 32 bit, kis-endian) és DSD; a 32 bites tárolóba a 24 bites forrás balra igazítva | a lebegőpontos vagy jobbra igazított típusokkal nem lenne garantált a bit-perfect lejátszás |
| DSD ASIO-n | alapból **natívan** (`kAsioSetIoFormat` → DSD), ha a meghajtó tudja a rátát; különben DoP; a beállításban választható „Natív / DoP” | a natív DSD a pontos út; a DoP tartalék, ha a DAC natívan nem fogadja jól |
| Adathiány | a visszahívás csenddel tölt: PCM-nél 0, natív DSD-nél `0x69`, DoP-nál a jelölők folytatásával | a DAC ne kattanjon, és DoP-nál ne essen ki a DSD-módból |
| Mód a felületen | az eszköz azonosítója dönti el: `asio:<meghajtó>` → ASIO, egyébként WASAPI | nem kell külön mentett mód, és a „Most szól” eszközmenüjéből is választható |
| Ellenőrzés | csak néma vizsgálat (meghajtó betöltése, képességek lekérdezése, `ASIOStart` nélkül); a hallgatásos próba a felhasználóé | a projekt szabálya: nincs hallható teszt |

## 2026. december 11. – Sor, listák, előadók, mappák (Windows)

| Téma | Döntés | Indoklás |
|---|---|---|
| A sor módosítása | a motor új művelete: `set_upcoming(után, címek)` a szóló szám utáni részt cseréli; ha a következő szám már elő volt dekódolva, a szóló számot ugyanonnan újranyitja | a „következőként”, az eltávolítás, a rendezés és a keverés így nem szakítja meg a lejátszást, és a hézagmentes átmenet is a helyes számra történik |
| Keverés | az app keveri a „Következik”-et (a választott szám szól először), és megjegyzi az eredeti sorrendet; kikapcsoláskor az visszaáll, az azóta hozzáadottak a végére kerülnek | a motor egyszerű marad (mindig sorrendben játszik), és a sor panel azt mutatja, ami tényleg szólni fog |
| Visszavonás | eltávolításnál és ürítésnél a sziget „Visszavonás” gombja a korábbi „Következik”-et állítja vissza; listánál a számot az eredeti helyére teszi vissza | a terv szerint törlés megerősítés nélkül, de visszavonhatóan |
| Rendezés húzással | saját húzható sorlista, borostyánszínű vonal jelzi a helyet; a fogantyúval indul | a Flutter beépített rendezője hézagot nyit, a terv vonalat kér; a sor többi része kattintható marad |
| Jobb klikkes menü | egy közös menü (szám, album, előadó, mappa, lista), a számok csak a választáskor töltődnek be; a rövidítések nyitott menüben működnek | a sorok olcsók maradnak, és minden nézetben ugyanaz a menü |
| „Most szól” | a W5 terv: lemez a tokból, üveg vezérlősáv; a jelút felugró panelben (a lejátszósávról is), a fájl adatai külön ablakban (I) | a kép a terv szerinti; a részletek egy kattintásra vannak, nem foglalnak helyet |
| Csökkentett mozgás | ha a Windowsban ki van kapcsolva az animáció, a lemez nem forog és nem csúszik, a hangoszlopok állnak | akadálymentesség |

## 2026. december 12. – A motor Androidon

| Téma | Döntés | Indoklás |
|---|---|---|
| Kimenet | **AAudio**, saját vékony FFI-vel (csak az API 26–28 függvényei); nem az `ndk` crate, nem Oboe | Android 10-től betölt (a 24/32 bites formátum hiányát a megnyitás jelzi); nincs C++-függőség |
| Bit-perfect USB | Android 14-től `setPreferredMixerAttributes` bit-perfect viselkedéssel, a pontos formátumra (16, 24 vagy 32 bites minták); a Java-rész a `vela_engine` csomagban, a motor JNI-n át hívja (a híd adja be egy felületen, a motor maga nem függ a JNI-től) | ez az egyetlen hivatalos út a változatlan jelhez Androidon; a beállítás a szám megnyitásakor történik, mert rendszerszintű, és a szám végén visszavonódik |
| Keverőn át | ha nincs bit-perfect út: megosztott mód, a jelút „Megosztott mód”-ot mutat; 24 bit 32 bites tárolóban (API 31-től), előtte 16 bit TPDF-ditherrel | a felhasználó lássa, hogy nem bit-perfect; Android 10–11 keverője csak 16 bites egészet fogad |
| DSD a keverőn át | saját DSD → PCM: két lépcsős, Kaiser-ablakos FIR decimálás (≈100 dB), 88,2 / 96 kHz, 24 bit, a teljes kitérés a teljes skálára (a szabványos DSD-szint így ≈ −6 dBFS) | a DoP a keverőn át zajjá válna; a 88,2 kHz elég a hallható sávhoz, és nincs túlvezérlés |
| A felület a fájlt látja | átalakításnál is a fájl eredeti formátuma megy a felületnek (`original_info`), a jelút „DSD → PCM”-et mond | a minőségjelzés a fájlról szól, az átalakítás a jelútban látszik |
| Ellenőrzés | gazdagépen egységtesztek (szinusz amplitúdója és zaja, csend, túlvezérlés, tekerés, ditheres bitcsökkentés, a lejátszó megosztott kimenettel); az emulátoron hang nélkül (`-no-audio`) csend-fájlokkal egy eldobható próba-app | a projekt szabálya: nincs hallható teszt; a bit-perfect USB-t a telefonnal a mérföldkőnél próbáljuk |

## 2026. december 12. – Közös Dart-mag

| Téma | Döntés | Indoklás |
|---|---|---|
| Közös kód | új csomag: `packages/vela_core` (munkamenet, kapcsolat, borítók, zenetár-adatok, lejátszásvezérlő, beállítások); a felület appokként külön marad | a Windows és az Android app ugyanazt a logikát használja, a felületük (oldalsáv vs. alsó menü) viszont más |
| Platformfüggő részek | a token tárolója felület (`TokenStore`), az app adja meg (Windows: DPAPI, Android: a rendszer kulcstárolója); az eszköz neve felülírható provider | a mag ne függjön Windows-API-tól |
| Teszt-segédek | `package:vela_core/testing.dart` (hamis motor, szerver, munkamenet) | mindkét app widget-tesztjei ezeket használják |
| Közös felületi elemek | az üvegpanel, a mező és az elnémuló hullám, a gombok, chipek, a sziget-üzenet és a húzható lista a `vela_ui`-ba került (a `vela_ui` így a Riverpodot is használja) | az Android-app ugyanazt a kinézetet és ugyanazokat az üzeneteket kapja |

## 2026. december 12. – Az Android-app

| Téma | Döntés | Indoklás |
|---|---|---|
| Minimális Android | Android 10 (API 29); a bit-perfect USB Android 14-től | a motor AAudio-kimenete 10-től betölt; a régebbi telefonok a keverőn át szólnak |
| Minőség hálózat szerint | Wi-Fi-n (és vezetéken) a Wi-Fi-s beállítás, alapból az eredeti fájl; mobilneten a mobilos, alapból FLAC 16/48. A döntés a hálózat típusán múlik, nem a szerver címén | VPN-en át mobilneten is magánhálózati a cím; a mobilnet adatforgalma számít |
| Átkódolt folyam a motorban | a szerver átkódolt válaszát (200, `Accept-Ranges: none`) a motor sorban tölti egy ideiglenes fájlba; tekeréskor új kérés `start=ms`-sel, a hosszt az új `X-Vela-Duration-Ms` fejléc adja | eddig a motor csak Range-dzsel letölthető fájlt fogadott, így mobilneten nem szólt semmi |
| Opus-dekóder | `symphonia-opus` (tisztán Rust, MPL-2.0), az Ogg előtöltését (pre-skip) a motor vágja le; a veszteséges kodekek 24 bites PCM-ként mennek tovább | nincs C-függőség és GPL; a 24 bit nem csonkítja a dekódolt lebegőpontos jelet |
| Médiavezérlők | `audio_service` (előtérszolgáltatás, értesítés, zárolt képernyő, gombok) és `audio_session` (hangfókusz, kihúzott fejhallgató) | a lejátszás a háttérben is fusson, és viselkedjen úgy, ahogy egy zenelejátszótól várható |
| Token | `flutter_secure_storage` (az Android kulcstárolója) | a token ne legyen olvasható a telefon fájljai között |
| QR | `mobile_scanner`; két tartalom: `vela://login` (belépés jelszó nélkül) és `vela://pair` (egy Windows gép kérésének jóváhagyása, a gép nevével); a kód kézzel is beírható | ugyanaz a párosítás, mint a Windows-appban és az adminban; kamera nélkül is használható |
| Közös elemek | az indítóképernyő, a jelszócsere, a belépés háttere, a lejátszásjelző, az üres állapot és a kedvencek csempéje közös (`vela_core`, `vela_ui`) | a két app ugyanúgy néz ki és ugyanazt mondja |

## 2026. december 12. – Dalszöveg

| Téma | Döntés | Indoklás |
|---|---|---|
| Források sorrendje | a szám melletti `.lrc`, aztán a fájl címkéje, végül (ha engedélyezett) az LRCLIB | a hallgató saját, kézzel javított szövege mindig nyer; a hálózat csak pótol |
| Online forrás | LRCLIB, alapból kikapcsolva; az admin kapcsolja be a webes admin Beállítások oldalán (`server_settings` tábla, `onlineLyrics`) | a szerver magától ne küldjön ki adatot a zenetárról; az LRCLIB ingyenes, kulcs nélküli, időzített szövegeket ad |
| Gyorsítótár | a talált szöveg végleg, a „nincs” 30 napig marad a `track_lyrics` táblában; hálózati hiba nem kerül bele | egy szám szövegét elég egyszer lekérni; a később feltöltött szöveg egy hónap múlva előkerül |
| Egyezés | `/api/get` címmel, előadóval, albummal és hosszal; ha nincs album vagy hossz, `/api/search`, és csak ±3 s-on belüli hosszú találat számít | ne jöjjön egy azonos című, de más felvétel szövege |
| Késleltetés és betűméret | a készüléken marad: a késleltetés számonként (±0,5 s lépésben), a betűméret egyben | a csúszás egy-egy felvételnél jelentkezik; a szerver adata közös, ez a hallgató ízlése |
| Kitöltés | az aktuális sor betűnként telik a következő sor kezdetéig, arányosan; a szónkénti LRC-jeleket egyelőre nem használjuk | a sorok többségében nincs szónkénti időzítés; az arányos kitöltés jól közelít |
| Helyi fájlok | a Windows-app helyi fájljainál egyelőre nincs dalszöveg | a motor olvasná, de ehhez a hídon új hívás kell; a szerver számainál működik |

## 2026. december 12. – Metaadatok

| Téma | Döntés | Indoklás |
|---|---|---|
| Hová kerül a javítás | az adatbázisba (`album_edits`, `track_edits`, csak a megváltoztatott mezők), nem a fájlokba; a terv „Mentés a fájlokba” gombja ezért „Mentés” | a zenei mappa csak olvasható (`:ro`), a DSF/DFF címkéjét nem lehet biztonságosan írni, és így a fájlok érintetlenek maradnak |
| Szkennelés | minden mappa beolvasása után a javítás újra rákerül a fájlok adataira; a „Visszaállítás a fájlok szerint” törli a javítást és újraolvastatja a mappát | a javítás ne vesszen el egy teljes újraszkenneléskor, de vissza lehessen vonni |
| Mi számít hiánynak | borító, előadó (ismeretlen), év, műfaj; a kiadó és a katalógusszám nem | a legtöbb fájlban nincs kiadó, így szinte minden album hiányosnak látszana |
| Online forrás | MusicBrainz és Cover Art Archive, alapból kikapcsolva (`onlineMetadata`); csak az admin gombnyomására kérdez | a szerver magától ne küldjön ki adatot; a MusicBrainz szabad, kulcs nélküli, és a borítók is szabadon letölthetők |
| Rátakorlát | legfeljebb 1 kérés másodpercenként; 503-nál 1,5, 3 és 5 s várakozással újrapróbál (vagy a `Retry-After` szerint) | a MusicBrainz ezt kéri, és a közös rátakorlátja kifogyásakor rövid ideig mindenkinek 503-at ad |
| Egyeztetés | a találatok közül elöl az, amelyikben ugyanannyi szám van; a kiválasztott kiadás kitölti az adatokat, a számok címét csak azonos számú számnál; mentés előtt minden átírható | egy albumnak sokféle kiadása van; az azonos számú a legvalószínűbb, de a döntés az adminé |
| Borító | a Cover Art Archive 1200 px-es előlapja (ha a kiadásnak nincs, a kiadáscsoporté); feltöltés JPEG/PNG, legfeljebb 20 MB; mindkettő a borítótárba kerül | elég nagy a nagy felbontású nézetekhez, de nem foglal feleslegesen helyet |

## 2026. december 12. – Zeneelemzés

| Téma | Döntés | Indoklás |
|---|---|---|
| Hol fut | külön Python-konténer (Essentia), amely csak a szerver API-ján dolgozik: munkát kér, letölti a fájlt, visszaküldi az eredményt | a szerver Rust-kódjába nem kerül AGPL-es kód; az elemző a zenei mappát nem látja, és akár másik gépen is futhat |
| Modellek | első induláskor tölti le őket a `models` kötetbe (SHA-256 ellenőrzéssel), nincsenek a képben | a modellek CC BY-NC-SA licencűek: így a kiadott kép nem terjeszti őket |
| Két szakasz | előbb a gyors jelfeldolgozás (tempó, ütemek, hangnem, hangosság, intro és outro) fut végig, utána a gépi tanulás; külön verzióval | az Automix és a hangerő-kiegyenlítés hamar használható, a lassabb gépi tanulás ráér |
| Erőforrások | a magok fele (legfeljebb 4) párhuzamosan, `nice 10`; alapból vár, ha az utolsó 10 percben valaki zenét hallgatott; szüneteltethető, és korlátozható 01–06 órára | a lejátszás és a szerver ne lassuljon |
| Hasonlóság | a Discogs-EffNet 512 elemű számszintű ujjlenyomata, normálva, pgvectorban (HNSW, koszinusz) | erre épül az ajánló, a rádió és a duplikátumkeresés |
| Energia és hangulat | a DEAM valencia–arousal (1–9 skála, 0–1-re vetítve); mellette hangulatcímkék (vidám, szomorú, nyugodt, agresszív, buli) és táncolhatóság | a térkép két tengelye így folytonos, a címkék a szűrésekhez kellenek |
| Az admin oldal (eltérés a tervtől) | saját menüpont (Tartalom → Zeneelemzés), nem a Beállítások alatt; a „Hangosság” csak számszintű (LUFS és valódi csúcs), albumszintű ReplayGain még nincs; nincs „Hardveres gyorsítás”; az ajánló és az Automix kártyája a saját lépésükkel érkezett (ugyanezen az oldalon) | az elemzés állapotát gyakran nézik, a GPU-t az Essentia-kép nem használja, és csak olyan kapcsoló legyen, ami mögött már van funkció |

## 2026. december 12. – Ajánló

| Téma | Döntés | Indoklás |
|---|---|---|
| Hol fut | a szerveren, Rustban, a pgvector HNSW-indexére építve; az appok csak kérnek | a hasonlósági ujjlenyomat a szerveren van, és így minden app ugyanazt ajánlja |
| Pontszám | 0,45 hasonlóság, 0,15 tempó (fél és dupla tempó is), 0,10 hangnem (Camelot-kerék), 0,15 energia és hangulat, 0,15 ismertség; a hiányzó adat súlya kimarad | a hangzás a fő szempont, a tempó és a hangnem miatt a sor DJ-szerűen folyik |
| Véletlen | Gumbel-mintavétel, a hőmérsékletet a „Hasonlóság szigorúsága” adja | ugyanaz a rádió kétszer ne legyen ugyanolyan, de 100-on teljesen kiszámítható |
| Változatosság | ugyanaz az előadó a beállított ablakon belül nem jön újra (ha nincs más, a legrégebben hallott); azonos album két száma sosem jön egymás után | egy album kétszer egymás után albumhallgatásnak tűnik, nem rádiónak |
| Napi mixek | négy hangulat (nyugalom, energia, fókusz, esti), a zenetárhoz mért relatív helyezés szerint, egy szám csak egy mixben, egy hangulat legfeljebb a számok negyedét kapja; felhasználónként és naponta állandó (hajnali 4-kor vált) | kis vagy egyhangú zenetárban is mind a négy mix megtelik, és napközben nem változik a választék |
| Visszajelzés | a 30 mp-en belüli átugrás gyengíti a számot, a „Ne javasold” kizárja (visszavonható); csak az ajánlott számokra számít | egy átugrás nem jelent tiltást, de ha sokszor ismétlődik, legyen hatása |
| Automatikus folytatás | ha a sorban legfeljebb két szám maradt, tízzel bővül; az appok beállításaiban kikapcsolható, a rádiónál mindig be van kapcsolva | a zene ne álljon meg, de aki csak egy albumot akar, azt ne zavarja |
| Az admin kártya | a Zeneelemzés oldalon, három csúszkával, a mentés a csúszka elengedése után fél másodperccel | az ajánló az elemzésre épül; külön mentés gomb nélkül is egyértelmű |
| Android (eltérés a tervtől) | a Felfedezés nem külön lap, hanem a kezdőlapon napi mixek és hangulat-gombok (tempótartomány nélkül) | a három fül marad; telefonon a tempócsúszka ritkán kell, és a mix a hangulat szerint is jó |
| Az okok a sorban | a szám mellett szövegként (az első ok), a teljes lista buboréksúgóban | kicsi helyen is olvasható, és nem kell hozzá új vezérlő |

## 2026. december 12. – Automix

| Téma | Döntés | Indoklás |
|---|---|---|
| Alapállapot | az appokban alapból ki; az eszközön kapcsolható (Windowson Ctrl+A is), az átmenet hossza is eszközönként állítható (2–16 mp, alap 8) | a Vela alapértéke a bit-perfect lejátszás; a keverés tudatos választás legyen |
| Mi keveredik | csak az átmenet; előtte és utána a motor a forrás bájtjait változtatás nélkül adja tovább, a jelút ezt mutatja („Automix · PCM”, majd újra „Bit-perfect”) | a felhasználó döntése: ne legyen rejtett feldolgozás |
| DSD és eltérő mintavétel (eltérés a tervtől) | nincs átmenet, a váltás hézagmentes és bit-perfect marad | a terv a DSD-t PCM-re alakítaná a keveréshez, de ez a teljes szám alatt feldolgozást jelentene |
| Tervezés | a szerver számolja (ütemek, outro, frázishatár, tempó, Camelot), a motor csak végrehajtja | az elemzés adatai a szerveren vannak; az appok egyformán viselkednek |
| Tempóillesztés | saját WSOLA (Rubber Band helyett, ami GPL); a két szám közös tempógörbén halad, az átmenet 75%-ánál a bejövő visszaáll az eredeti tempójára és bájtra pontosan folytatódik | nincs GPL-függőség, és a bejövő szám nagy része érintetlen marad |
| Ütköző hangnem | ha a hangnem-illesztés be van kapcsolva, rövid (3 mp-es) átúsztatás tempóillesztés nélkül | a hosszú, ütköző hangnemű keverés hamisan szól, a hirtelen váltás viszont zavaró |
| Keverési görbe | csak egyenletes teljesítményű görbe, választás nélkül | ez a leghangosság-hűbb; a többi görbe ritkán kell |
| ReplayGain | az átmenetben még nincs szintkiegyenlítés | a hangerő-kiegyenlítés külön lépés lesz |
| Illesztési kapcsolók | a tempó- és a hangnem-illesztés és az albumon belüli kikapcsolás a szerver beállítása (webes admin), az appokban csak megjelenik | a terv is az admin oldalra tette, és így minden eszközön ugyanúgy működik |
| „Átmenet kihagyása” | tekerés a pillanatnyi pozícióra: a kimenő szám elhallgat, a bejövő onnan szól tovább, újra bit-perfect | egyszerű, és pontosan azt csinálja, amit a gomb ígér |

## 2026. december 12. – Connect

| Téma | Döntés | Indoklás |
|---|---|---|
| Kapcsolat | minden app egy WebSocketen (`/api/connect`) kapcsolódik a szerverhez; az eszközlista és a vezérlés a szerveren át megy, az appok nem keresik egymást a hálózaton (nincs mDNS) | a felhasználó telefonja mobilneten is eléri a nappali gépét, és nem kell hozzá helyi hálózati jogosultság |
| Ki mit lát | az appokban mindenki csak a saját eszközeit; az admin a webes felületen mindenkiét, és szüneteltetheti a lejátszást | a családtagok egymás zenéjét ne vezéreljék véletlenül, de a szerver gazdája lássa, mi szól |
| Hol szól a zene | mindig a lejátszó eszközön, közvetlenül a szerverről; a vezérlő csak parancsot küld, és a szerver által továbbított állapotot mutatja | a jelút a lejátszó eszközön bit-perfect marad, a távirányító nem nyúl a hanghoz |
| Hangerő | nincs távoli hangerő (eltérés a tervtől: a telefonos lapról kimaradt a csúszka) | a hangerőt a DAC kezeli; szoftveres hangerő a bit-perfect utat törné meg |
| Átadás | a sor, a pozíció, a keverés és az Automix átkerül; a helyi fájlok nem (a szerver kihagyja őket, csak helyi fájlokból álló sornál hibát ad) | a másik eszköz a helyi fájlt nem éri el |
| Melyik eszköz aktív | amelyik elindítja a lejátszást, vagy ha még nincs ilyen, az első, amelyiknek sora van; a tétlen app magától a szóló eszköz távirányítója lesz | megnyitva rögtön a szóló zene látszik, és nincs külön „kapcsolódás” lépés |
| Állapot | a lejátszó változáskor és 5 mp-enként jelent, a vezérlő a pozíciót maga számolja tovább | kevés forgalom, mégis folyamatos tekerősáv |
| Kikapcsolás | az admin Beállításokban kapcsolható (alapból be); kikapcsolva a meglévő kapcsolatok bezárulnak, az appok 5 percenként újra megnézik | aki nem kéri, annál ne legyen nyitott kapcsolat |
| A Windows-gomb (eltérés a tervtől) | helyi lejátszáskor csak a Connect-jel látszik a lejátszósávon, a név csak távvezérléskor (borostyán) | a jelút-chip mellett kevés a hely, és a név akkor fontos, ha nem ez a gép szól |

## 2026. december 12. – Javítások az első valódi teszt után

| Téma | Döntés | Indoklás |
|---|---|---|
| Elemzés lejátszás közben | nem áll meg, csak lassít: egyszerre egy szám (a szerver `limit: 1`-et ad); az admin kapcsolója „Lejátszás közben lassítson” | a teljes megállás miatt hallgatás közben az elemzés „elakadtnak” látszott; egy szál `nice 10`-zel a lejátszást nem zavarja |
| Elemzés sebessége | folyamatos adagolás (amint egy szám kész, jön a következő), és alapból a magok fele, legfeljebb 8 (eddig 4) | a csoportos kérésnél a leglassabb szám feltartotta a többit; egy 16 magos gépen a 4 szál kevés |
| Kiadás típusa | album, koncertalbum, EP, kislemez; a címke (Picard: `RELEASETYPE`), a cím vége, végül a hossz dönt (fél óra fölött album, legfeljebb 3 rövid szám kislemez, legfeljebb 6 szám EP); az admin javíthatja, a MusicBrainz-egyeztetés átveszi. Az előadó oldalán külön szakasz („Albumok”, „Koncertalbumok”, „EP-k és kislemezek”), az albumoknál szűrő | a felhasználó kérte, hogy az EP-k, kislemezek és koncertalbumok ne keveredjenek az albumokkal; a legtöbb fájlban nincs típuscímke, ezért kell a becslés |
| Teljes újraolvasás a frissítéskor | a 0009-es migráció a meglévő albumoknak SQL-lel becsül típust, és minden verzió ujjlenyomatát törli, így a következő szkennelés a címkékből is újraolvassa | a típuscímke eddig nem került az adatbázisba |
| Hallható pozíció | a motor azt a pozíciót jelenti, ami épp szól, nem amit a kimenet pufferébe már beírt: a kiírt darabokat követi, és levonja a kimenet késleltetését (WASAPI/ASIO: a puffer tartalma; Androidon az AAudio időbélyege, benne a keverő és a Bluetooth késése) | Androidon a puffer (≈250 ms), a keverő és a Bluetooth miatt fél másodpercet is sietett a dalszöveg és az idősáv |
| Dalszöveg az LRCLIB-ről | a szabad keresés találatai közül (időzítettek előnyben) a hosszban legközelebbi felvétel szövege | más felvételhez (rádióváltozat, remaster) időzített szöveg siet vagy késik |
| „Folytasd” frissülése | a meghallgatás jelentése után (30 mp) a kezdőlap magától újratölt; közben a régi tartalom látszik | eddig csak kézi frissítésre változott |
| Tekerés lassú kapcsolaton | a sáv a kért helyen marad, amíg a motor meg nem erősíti (a régi helyről jövő pozíciót 15 mp-ig nem mutatja); a sorban álló tekerésekből csak az utolsó fut le; a letöltés csak annyit vár a sorban érkező adatra, amennyi a mért sebességgel 0,75 mp alatt megjön, különben a kért helyre ugrik | eddig a sáv visszaugrott, ezért többször kellett kattintani, és minden kattintás újabb letöltést indított |
| MQA | felismerés a címkéből (`MQAENCODER`, `ORIGINALSAMPLERATE`) és a jelbe rejtett szinkronszóból (L XOR R, ugyanazon a bithelyen kétszer), külön „MQA” szűrő/lista, türkiz jelvény; kibontás nincs | a dekódolás licencköteles; az MQA-képes DAC bontja ki, ha bit-perfect kapja. A jelbeli felismerést a nyilvános leírás alapján írtuk, valódi MQA-fájlon még nem próbáltuk |
| EXPLICIT | az iTunes-jelölésből (MP4 `rtng`, ID3v2 / Vorbis `ITUNESADVISORY`, Vorbis `EXPLICIT`), 1 vagy 4 = szókimondó; kis „E” a cím mellett, albumon ha bármelyik száma az | a megszokott jel a streamingappokból; szűrni nem kell (a felhasználó jelölést kért) |
| Új sor betöltése | a dekódolás alatt álló szám csak akkor marad, ha az új sorban ugyanott ugyanaz a fájl áll | hiba volt: másik album azonos sorszámú számára váltva (pl. mindkettő az első) a régi szám szólt újra az elejéről, a felületen már az új címével |
| Kimenet választása Androidon | a jelút lapján és a beállításokban: Automatikus (USB DAC-ra bit-perfect, ha lehet, különben ahová a rendszer küldi), vagy a csatlakoztatott hangszóró, vezetékes fejhallgató, USB DAC, Bluetooth; az AAudio a választott eszközre nyit; az USB DAC sora megmutatja, milyen formátumokban ad a telefon bit-perfect módot, és ha egyikben sem, a logcatbe kiírja a DAC összes keverő-beállítását | eddig nem lehetett választani, és nem látszott, miért szól a keverőn át a DAC; Bluetooth-on bit-perfect nem lehet (a rendszer újrakódol), ezt a lap meg is mondja |
| Töltés jelzése | ugrás, tekerés vagy betöltés után, amíg a pozíció nem lép, és ha lejátszás közben 1,2 mp-ig nem lép: a lejátszógomb forgó ívet mutat, és nem nyomható | a hallgató lássa, hogy tölt, és ne kattintson közbe |
| MusicBrainz | megszakadt kapcsolatnál és időtúllépésnél is újrapróbál; a válaszok és az előnézeti borítók egy óráig a memóriában maradnak (legfeljebb 256 elem); a Cover Art Archive időkorlátja 15/20/30 mp | a MusicBrainz terheléskor bontja a kapcsolatot, az archive.org pedig gyakran 8 mp-nél lassabb |

## 2026. december 12. – Windows-telepítő és frissítő

| Téma | Döntés | Indoklás |
|---|---|---|
| Telepítő | saját: egy Rust váz (`vela-setup.exe`, ikonnal, rendszergazda nélküli manifeszttel), a végére fűzve a tömörített Windows-build (`VELAPAK1` formátum, SHA-256-tal); a váz ideiglenes mappába bont, és a Velát telepítő módban indítja, a képernyőket maga az app rajzolja | a választott „A – Hi-fi doboz” kinézet (design/tervek/telepito-valasztas.md) így pontosan megvalósítható; nincs külső telepítőkészítő és böngészőmotor |
| Hely és jogok | `%LOCALAPPDATA%\Programs\Vela`, rendszergazda nélkül; Start menü és kérésre asztali parancsikon; bejegyzés a „Telepített alkalmazások” közé (HKCU) | nincs UAC-kérdés, a frissítés is a felhasználó jogaival fut |
| Csere | előbb a `Vela.uj` mappába másol, és csak a végén cserél (a régi `Vela.regi` lesz, majd törlődik); másolás közben megszakítható | megszakításnál vagy hibánál a régi telepítés érintetlen marad |
| Futó Vela | a telepítő megnézi, fut-e Vela a célmappából; ha igen, „A Vela most fut” képernyő felajánlja a bezárását (az ablaka bezárást kap, mint a ✕-re) | ne a fájlcsere akadjon el félúton |
| Idegen mappa | a választott mappa alá `Vela` almappa kerül; nem üres, idegen mappába nem telepít | eltávolításkor se törölhessünk idegen fájlt |
| Frissítés forrása | a GitHub-kiadások közül a legújabb (`releases/latest`), címke `vX.Y.Z`; benne `Vela-Setup-X.Y.Z.exe` és `.sha256`; csak a saját tároló letöltési címéről; az előzetes kiadást (prerelease) nem ajánlja | a kérés: GitHubról, verziószámmal; az előzetes kiadással próbálni lehet |
| Mikor keres | telepített példányban indulás után 20 mp-cel, legfeljebb 12 óránként (kikapcsolható), kézzel a beállítások „Frissítés” részében; a felső sávban jelzés, ha van újabb | ne zavarjon, de ne is maradjon le |
| Ellenőrzés | a letöltött telepítő SHA-256-ja egyezzen a kiadás `.sha256` fájljával, különben törlődik; kódaláírás nincs, ezért a SmartScreen az első futtatáskor figyelmeztet | a saját kulcsos aláírás (a terv szerint) kulcsot igényel: nyitott kérdés |
| Frissítés a dal végén | ha ezen a gépen szól valami, a letöltés után a szóló szám végéig vár („Most” gombbal azonnal); a telepítő frissítő módban kérdés nélkül cserél, és elindítja az új Velát | ne a zene közepén álljon le |
| Eltávolítás | a beállítások (bejelentkezés, kimenet, Automix) alapból megmaradnak, a borító-gyorsítótár alapból törlődik; az app mappáját a kilépés után egy kis parancsfájl törli | újratelepítéskor ne kelljen újra bejelentkezni |
| ASIO a kiadásban | a nyilvános telepítő ASIO nélkül készül (WASAPI kizárólagos és megosztott mód, DSD DoP-pal); ASIO-s buildet csak saját használatra fordítunk | az ASIO SDK-t a Steinberg-licenc alapján saját használatra fordítjuk be; a továbbadáshoz külön megállapodás kellhet (kérdésként felírva) |
| Ami a tervből kimaradt | indítás a Windowszal (tálca), fájltársítás, csendes telepítés (`/quiet`), angol nyelv | az appban még nincs tálcás rész és parancssori fájlmegnyitás; kérdésként felírva |
