# Vela-szerver

Rust (axum) · PostgreSQL + pgvector · Docker (Debian/Ubuntu).

Feladatai: zenetár-szkennelés (helyi lemez és NAS), metaadatok (javítás, MusicBrainz), felhasználók,
streamelés (eredeti fájl byte-range kérésekkel, igény szerinti átkódolás), Connect (WebSocket),
dalszöveg (helyi források + LRCLIB), ajánló. A webes admin felületet is ez szolgálja ki.

## Amit most tud

- **Zenetár-szkennelés**: FLAC, WAV, AIFF, ALAC/M4A, MKA, DSF, DFF. Beolvassa a címkéket, a
  formátumot és a borítót. Induláskor, naponta egyszer (`VELA_SCAN_AT`) és kérésre fut.
- **Albumok és verziók**: minden kiadásmappa egy albumverzió. Az azonos című és előadójú
  albumokat a „Javításra vár” lista jelzi, és egy kéréssel egy album verzióivá vonhatók össze
  (A/B váltáshoz).
- **Zenetár-API**: albumok, előadók (betű szerinti ugrással), számok szűrőkkel, keresés
  (ékezet- és írásjel-független), mappaböngészés (a figyelt mappák szerkezete), borítók több
  méretben, „Javításra vár” lista.
- **Stream**: az eredeti fájl byte-range kérésekkel (tekeréshez), vagy átkódolva mobilnethez
  (`?format=flac|opus256|opus128`, ffmpeg kell hozzá, lásd lent).
- **Hallgatói funkciók**: lejátszási listák (sorrend húzással), kedvenc számok és albumok,
  lejátszási előzmények, kezdőlap (folytatás, nemrég hozzáadva, nemrég hallgatva). Mind
  felhasználónként külön.
- **Dalszöveg**: a szám melletti `.lrc` fájlból (időzítve) vagy a fájl címkéjéből
  (`/api/tracks/{id}/lyrics`). Ha az admin a Beállítások oldalon bekapcsolja, ami helyben nincs,
  azt az LRCLIB-ről kéri (lásd lent).
- **Metaadatok**: a webes admin Metaadatok oldalán javíthatók az album és a számok adatai és a
  borító. A javítás az adatbázisba kerül (a zenei fájlokhoz a szerver nem nyúl), és az
  újraszkennelés után is megmarad. Ha az admin bekapcsolja, a MusicBrainzzel egyeztethető
  (lásd lent).
- **Zeneelemzés**: a külön elemző konténer ([`analyzer/`](../analyzer)) a szerver API-ján kér
  munkát, és visszaküldi a tempót, az ütemeket, a hangnemet, a hangosságot, az intro és outro
  pontokat, az energiát, a hangulatot, a műfajt és a hasonlósági ujjlenyomatot (pgvector). Az
  állapotot és a zenetár térképét a webes admin Zeneelemzés oldala mutatja (lásd lent).
- **Ajánló**: napi mixek hangulat szerint, végtelen rádió egy számból, albumból vagy
  előadóból, a lejátszási sor automatikus folytatása, hasonló számok és hangulat- és
  tempó-mix, mind az elemzés hasonlósági ujjlenyomatára és a hallgató előzményeire építve,
  felhasználónként külön (lásd lent).
- **Vela Connect**: egy felhasználó appjai látják egymást, és vezérlik egymás lejátszását, vagy
  átadják egymásnak (lásd lent).
- **Párosítás**: új eszköz belépése jelszó nélkül, egy bejelentkezett eszköz 6 jegyű kódjával
  vagy QR-kódjával (lásd lent).
- **Felismerés a helyi hálózaton**: a szerver mDNS-en hirdeti magát (`_vela._tcp`), az appok
  belépőképernyője így magától megtalálja.
- **Felhasználók és bejelentkezés**: admin és hallgató szerep. Az admin hoz létre fiókot
  ideiglenes jelszóval, amit az első belépéskor le kell cserélni. Eszközönként külön,
  visszavonható munkamenet: az appok `Bearer` tokent kapnak, a webes admin HttpOnly sütit.
  Csak a `/api/health`, a borítók, az első beállítás és a belépés nyilvános.

Még nincs benne: MP3/AAC, fájlfigyelés (a változást a napi vagy a kézi szkennelés veszi észre).

## Bejelentkezés

- **Első indítás**: amíg nincs felhasználó, a szerver egyszeri **beállítókódot** ír a naplóba
  és a `VELA_DATA_DIR/setup-code` fájlba. Ezzel hozható létre az első admin
  (`POST /api/setup`); utána a kód megszűnik.
- **Szerepek**: az *admin* mindent kezel (zenemappák, szkennelés, javítás, felhasználók); a
  *hallgató* böngészik és lejátszik.
- **Új felhasználó**: az admin hozza létre (`POST /api/users`); ha nem ad meg jelszót, a
  szerver generál egy ideiglenest (pl. `k7mq-x3pa-9rtn`). Amíg a felhasználó le nem cseréli,
  csak a saját fiókját éri el.
- **Munkamenetek**: eszközönként egy; tétlenség után lejárnak (web 30 nap, app 365 nap).
  Jelszócserénél a többi eszköz kilép; az admin bármelyik eszközt kiléptetheti, a
  felhasználót letilthatja.
- **Védelem**: Argon2id jelszó-hash; az adatbázisban csak a tokenek hash-e van; hibás
  jelszóból forrásonként és fiókonként legfeljebb 10 próbálkozás 15 percenként; a webes süti
  `SameSite=Strict`, és sütivel módosító kérés csak ugyanarról az oldalról jöhet.
- **Elfelejtett jelszó**: az admin új ideiglenes jelszót adhat (`POST /api/users/{id}/password`),
  vagy a szerver gépén: `vela-server reset-password <felhasználónév>`.

## Párosítás

Két irány, mindkettő egyszer használható, 2 percig érvényes, 6 jegyű kóddal (a QR-kód ugyanezt
viszi):

- **Kód a bejelentkezett eszközön** (pl. a Windows app mutat egy QR-kódot, a telefon
  beolvassa): `POST /api/pair/grants` → kód; az új eszköz `POST /api/pair/redeem` → belépett
  (`app` munkamenet). A kódot mutató eszköz a `GET /api/pair/grants/{kód}` címen látja, hogy
  beléptek-e vele.
- **Kód az új eszközön** (pl. a Windows app belépőképernyője mutat kódot, a telefonon
  jóváhagyod): `POST /api/pair/requests` → kód és titok; a bejelentkezett eszköz megnézi
  (`GET /api/pair/requests/{kód}`) és jóváhagyja (`…/approve`) vagy elutasítja (`…/reject`);
  az új eszköz addig a `POST /api/pair/requests/claim` címen kérdezget (a titokkal), és
  jóváhagyás után egyszer megkapja a munkamenetet.

A kódokat a szerver csak a memóriában tartja (újraindításkor elvesznek). Hibás kódokból
forrásonként, illetve fiókonként korlátozott számú próbálkozás jár.

## Átkódolás

A lejátszás alapból az eredeti fájl, bitre pontosan. Mobilnethez vagy lassú távoli
kapcsolathoz a stream végpont átkódolva is adja (`/api/tracks/{id}/stream?format=…`):

| `format` | Kimenet |
|---|---|
| `original` (alapból) | az eredeti fájl, `Range` támogatással |
| `flac` | FLAC, legfeljebb 16 bit / 48 kHz: a 44,1 kHz-es család 44,1-re, a 48-as 48-ra kerül (soxr, ditheres bitcsökkentés) |
| `opus256`, `opus128` | Opus Ogg-ban, 48 kHz, legfeljebb sztereó |

A DSD az átkódolt formátumokban PCM-re alakul. Átkódolásnál a tekerés a `start` paraméterrel
megy (ms), a kimenet formátumát az `X-Vela-Format` fejléc mondja meg. Egyszerre legfeljebb 4
átkódolás fut. Az ffmpeg nincs a szerverben: a Docker-kép és a Windows-csomag a saját, csak LGPL-es
buildünket tartalmazza (`tools/ffmpeg`); máshol a szerver mellett, majd a `PATH`-ban keresi (vagy
`VELA_FFMPEG`). Ha nincs, vagy soxr nélkül fordult, az átkódolt kérések
`503`-at adnak; az elérhető formátumokat a `/api/health` `transcoding` mezője sorolja fel.

## Dalszöveg

A `GET /api/tracks/{id}/lyrics` sorrendben keres:

1. a hangfájl melletti, azonos nevű `.lrc` fájl (UTF-8, UTF-16 vagy Latin-1);
2. a fájl címkéje (FLAC/Vorbis `LYRICS`, ID3 `USLT`, MP4 `©lyr`);
3. ha az admin bekapcsolta az **online dalszövegeket** (Beállítások → Online források), az
   [LRCLIB](https://lrclib.net). A választ (azt is, ha nem talált) eltárolja: a talált szöveget
   végleg, a „nincs” választ 30 napig. Hálózati hibát nem tárol. A kérésben csak a cím, az
   előadó, az album és a hossz megy el, a `User-Agent` a Vela neve és a repó címe.

A válasz `{source, synced, instrumental, lines: [{ms, text}]}`; ha nincs szöveg, `404 no_lyrics`.
Az LRC-ből a több időbélyeges sorokat, az `[offset:]` fejlécet és a szónkénti `<mm:ss.xx>`
jeleket is kezeli. Az online forrás alapból ki van kapcsolva.

## Metaadatok

A szerver a zenei mappát csak olvassa (Dockerben `:ro`), és a DSF/DFF fájlokba amúgy sem lehet
megbízhatóan írni. Ezért a webes adminban javított adatok az adatbázisba kerülnek
(`album_edits`, `track_edits`): csak a megváltoztatott mezők, és minden szkennelés után újra
rákerülnek a fájlokból olvasott adatokra. Egy album javítása az összes verziójára érvényes.

- `GET /api/metadata/albums?filter=incomplete|all|edited&q=` – a hiányos (nincs borító, előadó,
  év vagy műfaj), az összes, illetve a javított albumok;
- `GET` / `PUT /api/metadata/albums/{id}` – az album adatai, számai, borítója; mentéskor csak az
  lesz javítás, ami eltér a mostanitól;
- `POST /api/metadata/covers` – borítókép feltöltése (JPEG vagy PNG, legfeljebb 20 MB);
- `DELETE /api/metadata/albums/{id}` – a javítások törlése és a mappa azonnali újraolvasása (ha
  épp fut egy szkennelés, vagy a mappa nem érhető el, szkennelést indít helyette).

Ha az admin bekapcsolja az **online metaadatokat** (Beállítások → Online források), az
„Online egyeztetés” a [MusicBrainzen](https://musicbrainz.org) keres
(`GET /api/metadata/albums/{id}/matches`, `GET /api/metadata/releases/{mbid}`), a borítót a
[Cover Art Archive](https://coverartarchive.org)-ból tölti le (1200 px). Csak az admin
kérésére kérdez, legfeljebb másodpercenként egyszer (ez a MusicBrainz szabálya), és ha a
MusicBrainz épp foglalt, néhányszor újrapróbálja. A kérésben a keresett cím, előadó és a
számok száma megy el, a `User-Agent` a Vela neve és a repó címe. Alapból ki van kapcsolva.

Ha az admin bekapcsolja az **előadói adatokat** (Beállítások → Online források), az appok
előadókártyája (`GET /api/artists/{id}/info`) a [MusicBrainzről](https://musicbrainz.org) kapja
az előadó országát, alakulási (születési) évét és műfajait, a
[Wikipédiából](https://www.wikipedia.org) pedig egy 2–3 mondatos leírást (magyarul, ha van
magyar cikk, különben angolul) és a cikk képét (legfeljebb 1200 px, a borítótárba kerül).
Forrásmegjelölés: „Leírás: Wikipédia (CC BY-SA)”. Az előadót előbb a zenetár kiadásainak
MusicBrainz-azonosítójával, aztán egy albumcímmel, végül pontos névegyezéssel keresi; ha nincs
megbízható találat, nem ír ki semmit, és 90 napig nem keresi újra. Előadónként egyszer kérdez,
egyszerre egy előadót, a MusicBrainzt legfeljebb másodpercenként egyszer. Kifelé az előadó neve
és egy-két albumának címe megy, felhasználói adat nem. Alapból ki van kapcsolva; kikapcsolás
után a már letöltött adatok megmaradnak.

### A kiadás típusa

Minden album kap egy típust: `album`, `live` (koncertalbum), `ep` vagy `single` (kislemez). Az
appok ez alapján külön szakaszban mutatják az előadó albumait, koncertalbumait, EP-it és
kislemezeit, és az albumok listája szűrhető (`GET /api/albums?release=album|live|ep`, az `ep`
a kislemezeket is hozza). A típus forrása sorban:

1. a fájl címkéje (`RELEASETYPE`, `MUSICBRAINZ_ALBUMTYPE`, ID3-ban `MusicBrainz Album Type`),
   ahogy a MusicBrainz Picard írja; az `album; live` koncertalbum;
2. a cím vége („– Single”, „(EP)”, …);
3. a hossz: fél óránál hosszabb kiadás album (koncertalbum, ha a címe „Live at…”,
   „(Live)”, „Unplugged”, „koncert” és hasonlók); legfeljebb 3 szám, mind 10 percnél rövidebb:
   kislemez; legfeljebb 6 szám: EP.

A webes admin metaadat-szerkesztőjében a típus javítható, és az online egyeztetés a MusicBrainz
kiadáscsoportjának típusát is átveszi.

## Parancsok

| Parancs | Leírás |
|---|---|
| `vela-server` | a szerver indítása |
| `vela-server users` | a felhasználók listája |
| `vela-server reset-password <név>` | új ideiglenes jelszó; a felhasználó minden eszköze kilép |
| `vela-server openapi` | az API OpenAPI-leírása a kimenetre |

Dockerben: `docker compose exec server vela-server reset-password <név>`.

## Szkennelés röviden

- **Kiadásmappa**: a hangfájl mappája, vagy ha az lemezmappa (`CD1`, `Disc 2`, `Lemez 2`…),
  akkor a szülője. Egy kiadásmappában az albumcím szerint csoportosít; ha ugyanazzal a címmel
  több albumelőadó van, előadónként is szétválaszt. A címek végi lemezjelölés („… CD2”,
  „(Disc 1)”) nem számít külön albumnak.
- **Gyors újraszkennelés**: mappánként ujjlenyomatot tárol (a hang- és képfájlok neve, mérete,
  módosítási ideje). A változatlan mappákat nem olvassa újra; a `force` kérés mindent újraolvas.
- **Borító**: a beágyazott kép, ennek híján a mappa legvalószínűbb előlapja (`cover`, `folder`,
  `front`, a cím a fájlnévben…), a lemezmappákban és a `Covers` / `Artwork` / `Scans`
  almappákban is. A hátlapot, a CD-képet, a bookletet és a spektrumképet kihagyja. Tartalom
  szerint tárolja (`{hash}.jpg`); a kisebb méretek első kéréskor készülnek.
- **Címke nélküli fájlok**: a cím és az év a mappanévből jön („1982 - The Number Of The Beast
  [Vinyl 24-96]” → „The Number Of The Beast”, 1982), a sorszám a fájlnévből.
- **Biztonság**: ha egy zenemappa nem érhető el (pl. lecsatolt NAS), vagy üres, miközben az
  adatbázisban vannak albumai, a szkenner nem töröl semmit, csak hibát jegyez a mappához.
- **Hibás fájlok**: a „Javításra vár” lista mutatja őket, érthető üzenettel (pl. „a fájl eleje
  üres, valószínűleg még tart a letöltése”).

## Zeneelemzés

Az elemző külön konténer, és csak a szerver API-ján dolgozik (a zenei mappát nem látja). Saját
tokennel azonosítja magát: ezt a szerver első induláskor az adatmappába írja (`analyzer-token`),
vagy a `VELA_ANALYZER_TOKEN` adja meg. Az elemző végpontjai csak ezzel a tokennel, az adminéi
csak admin-munkamenettel érhetők el.

- `POST /api/analyzer/claim` – munkát kér (`{worker, version: {signal, model, label}, threads, max}`);
  előbb a jelfeldolgozás (`signal`) fut végig, utána a gépi tanulás (`model`). Egy kiosztott
  munkát 30 percig más nem kap meg. Ha nincs munka vagy várni kell, `retryAfter` másodperc múlva
  kérdezzen újra; a várakozás oka a `waiting`: `paused` (az admin szüneteltette), `night` (csak
  01–06 óra között fut). Ha az utolsó 10 percben valaki zenét hallgatott, nem vár, csak lassít:
  a `waiting` ilyenkor `playback`, a `limit` pedig 1 (egyszerre ennyi elemzés fusson);
- `GET /api/analyzer/tracks/{id}/file` – a hangfájl (byte-range kérésekkel is);
- `PUT /api/analyzer/tracks/{id}/signal`, `PUT …/model` – az eredmény vagy a hiba oka. A
  szerver ellenőrzi az értékeket, és ha a fájl közben megváltozott (méret, módosítás ideje),
  409-cel elveti; ilyenkor a szám újra sorra kerül.
- Admin: `GET /api/analysis` (állapot, jellemzők, becsült idő, elemzők),
  `POST /api/analysis/reanalyze` (minden szám újra sorra kerül; a régi eredmény addig marad),
  `GET /api/analysis/map?limit=` (energia–hangulat pontok a térképhez, műfajjal).

Ha egy szakasz verziója az elemzőben nő, a szerver minden számot újra kioszt abból a szakaszból.

## Ajánló

Az elemzett számokból válogat, a hallgató saját előzményei (az utolsó 90 nap lejátszásai és
a kedvencek) szerint. Minden végpont bármelyik bejelentkezett felhasználónak elérhető; a
válaszban a számok mellett az okok is ott vannak (`reasons`: `seed`, `tempo`, `key`,
`mood:<hangulat>`, `favorite`, `often`, `rare`, `similar`), valamint a tempó és a Camelot-jel.

- `GET /api/discover` – a Felfedezés oldal: a négy napi mix (nyugalom, energia, fókusz, esti),
  a „Mert sokat hallgattad” albumok és a ritkán hallott albumok. A napi mixek naponta (helyi idő
  szerint hajnali 4-kor) cserélődnek, és egy napon belül nem változnak;
- `GET /api/mixes/{mood}` – egy napi mix számai;
- `POST /api/radio` – végtelen rádió (`{trackId | albumId | artistId, limit}`); 409
  `not_analyzed`, ha a kiindulás még nincs elemezve;
- `POST /api/recommendations/continue` – a sor folytatása (`{recent, exclude, limit}`): az
  utolsó számokhoz illő újak, a már szóltak nélkül;
- `GET /api/tracks/{id}/similar` – a leginkább hasonló számok (mindig ugyanazok);
- `POST /api/mixes` – hangulat- és tempó-mix (`{mood, bpmMin, bpmMax, limit}`);
- `POST /api/recommendations/feedback` (`{trackId, kind: skip | hide}`) és
  `DELETE /api/recommendations/feedback/{id}` – az átugrás gyengíti, a „Ne javasold” kizárja a
  számot az ajánlásokból (visszavonható).

A pontszám a hasonlóság, a tempó (fél és dupla tempó is), a hangnem (Camelot-kerék), az
energia és hangulat, valamint az ismertség keveréke; a sorrend egy véletlen mintavétel, amelyet
a beállítások hangolnak (`server_settings`, a webes admin Zeneelemzés oldalán):

| Beállítás | Alap | Hatás |
|---|---|---|
| `recommendDiscovery` | 40 | 0: inkább ismerős kedvencek, 100: inkább ritkán hallott dalok |
| `recommendStrictness` | 60 | 100: mindig a leginkább hasonló jön, 0: lazább, változatosabb sor |
| `recommendArtistSpacing` | 70 | ugyanaz az előadó ennyi dalon belül nem jön újra (0: bármikor, 100: 6 dal) |

Ugyanannak az albumnak két száma sosem jön egymás után.

## Automix

DJ-szerű átmenetek a lejátszási sor egymást követő számai között. A szerver csak megtervezi
őket; a keverést a lejátszómotor végzi, és csak magát az átmenetet keveri, előtte és utána a
lejátszás bit-perfect marad. Az appokban alapból ki van kapcsolva.

- `POST /api/automix/plan` (`{tracks, length}`) – az átmenetek a megadott sorrendben (legfeljebb
  200 szám; `length` 2–16 mp, alapból 8). Bármelyik bejelentkezett felhasználó kérheti. Minden
  szomszédos, már elemzett párra egy elem jön (`from`, `to`, `kind`); a még nem elemzett számok
  körül nincs átmenet:
  - `mix`: átmenet; `outAt` a kimenő számban (ütemre, lehetőleg az outro egy 8 vagy 16 ütemes
    frázishatárán), `inAt` a bejövő első üteme, `length` egész ütemekre kerekítve, rövid
    számoknál legfeljebb a szám fele; ha a két tempó (fél vagy dupla tempóval is) legfeljebb
    6%-ra van, `syncBpm` a bejövő illesztett tempója. Felismert tempó nélkül egyszerű
    átúsztatás a szám végén;
  - `short`: ütköző hangnemek, rövid (legfeljebb 3 mp-es) átúsztatás tempóillesztés nélkül;
  - `album`: egy album egymást követő számai, az eredeti átmenet szól;
  - `format`: DSD, vagy eltérő mintavétel vagy csatornaszám, a váltás bit-perfect és hézagmentes marad;
  - `none`: ismeretlen hossz, vagy olyan rövid számok, hogy az átmenet 1 mp-nél rövidebb lenne.

A válasz a szerver beállításait is visszaadja; ezeket a webes admin Zeneelemzés oldalán, az
„Automix alapértékek” kártyán lehet állítani:

| Beállítás | Alap | Hatás |
|---|---|---|
| `automixTempoMatch` | be | a bejövő tempóját a kimenőéhez igazítja (legfeljebb 6%, a hangmagasság nem változik) |
| `automixKeyMatch` | be | hosszú átmenet csak harmonikusan illeszkedő hangnemeknél (Camelot-kerék) |
| `automixSkipAlbums` | be | albumon belül nincs átmenet |

## Connect

Egy felhasználó appjai (Windows, Android) látják egymást, és vezérlik egymás lejátszását: a
telefon távirányító lehet a nappaliban, ahol a PC a DAC-on szól. Átadáskor a lejátszás másik
eszközön folytatódik ugyanott (sor, pozíció, véletlen sorrend, Automix). A zene mindig közvetlenül
a szerverről szól azon az eszközön, amelyik játssza, így a minőség nem romlik.

- `GET /api/connect` – WebSocket, csak az app munkamenetével (`Bearer` token). A webes admin
  nem csatlakozhat eszközként. Az üzenetek JSON-ok, a `type` mező szerint:
  - az app küldi:
    - `hello` (`platform`: `windows` | `android`, `output`: a kimenet neve);
    - `queue` (`revision`, `items`: `{id}` a szerver számainál, `{name}` helyi fájlnál);
    - `state` (`revision`, `index`, `positionMs`, `playing`, `shuffle`, `automix`, `automixLength`,
      `format`), változáskor és lejátszás közben néhány másodpercenként;
    - `command` (`target`, `command`);
    - `transfer` (`from`, alapból a most szóló eszköz; `to`);
  - a szerver küldi:
    - `welcome` (saját azonosító, eszközök, a most szóló eszköz);
    - `devices`;
    - `state` és `queue` (a másik eszköz sora a számok adataival);
    - `command` (a parancs számainak adataival);
    - `takeover` (ezt a sort kell folytatni);
    - `released` (átadás után itt meg kell állni);
    - `error`.
- Parancsok (`action`): `play`, `pause`, `stop`, `next`, `previous`, `jump` (`index`), `seek`
  (`positionMs`), `load` (`tracks`, `start`), `append`, `playNext` (`tracks`), `move` (`from`, `to`:
  a „Következik” listán belül), `remove` (`index`: a sorban), `clear` (a „Következik” ürítése),
  `shuffle` (`on`), `automix` (`on`, `length`).
- `GET /api/connect/devices` – a saját eszközeim: az app munkamenetei, a csatlakozottak
  állapotával és szóló számával. Az offline eszköz az utolsó használat idejével jön.
- `POST /api/connect/devices/{id}/command` – parancs REST-en. A saját eszközödnek küldheted;
  az admin bárkiének.
- `GET /api/connect/sessions` – az admin listája: minden most csatlakozott eszköz.
- A szerver a memóriában tartja az állapotot. Az app újracsatlakozáskor újra elküldi.
  Kijelentkezéskor vagy visszavont munkamenetnél a kapcsolat bezárul.
- Helyi fájl (a Windows-app „Megnyitás” menüjéből) nem adható át, csak a szerver számai.
- A hangerőt a DAC kezeli: a Connect nem állít hangerőt, a lejátszás bit-perfect marad.
- A `connectEnabled` beállítással (alapból be) az admin kikapcsolhatja; ilyenkor minden
  kapcsolat bezárul.

## Videók

Videoklipek és koncertfelvételek külön mappákból (`VELA_VIDEOS`, vagy az adminban). A szerver felismeri, mi van a fájlban (ffprobe): a konténert, a képet (kodek, felbontás, HDR10/HLG/Dolby Vision) és a hangot. Az előadót, a címet és az évet a fájl címkéiből vagy a nevéből veszi („Előadó - Cím [2016].mkv”, vagy egy előadó nevű almappa). A posztert a videó melletti képből (`<név>-poster.jpg`) veszi, ha nincs ilyen, egy képkockából; HDR-nél tónusleképezéssel.

- **Kép:** a kliens a videót változatlanul kapja (`/api/videos/{id}/file`, `Range`-dzsel), átkódolás nincs.
- **Hang:** a Vela hangmotorja játssza, nem a videólejátszó (bit-perfect, DAC-hangerő), a kép ehhez igazodik. A szerver a hangsávot egyszer kivonja FLAC-ba (`/api/videos/{id}/audio`):
  - a FLAC változatlanul megy át;
  - a PCM, az ALAC és a TrueHD bit-pontosan FLAC-ba kerül;
  - a veszteséges kodekek dekódolva, 24 biten.

  A csatornák megmaradnak: sztereó DAC-on a motor keveri le őket.
- **Koncertek:** a 20 percnél hosszabb, vagy legalább 3 fejezetes felvételt a szerver számokra bontja, a lejátszó így mutatja, melyik szám mikor szól. A források, sorrendben:
  1. A fájl saját fejezetei.
  2. A MusicBrainz számlistája (ha be vannak kapcsolva az online metaadatok). A szerver a videó hosszához legjobban illő kiadást és lemezt választja, a számhatárokat pedig a hanganyag halk pontjaihoz igazítja.
  3. Kézzel, az adminban (`PUT /api/videos/{id}/chapters`).

  A számok a zenetár azonos című számaihoz kötődnek (ugyanaz az előadó).

## Beállítások (környezeti változók)

| Változó | Alapérték | Leírás |
|---|---|---|
| `VELA_DATABASE_URL` (vagy `DATABASE_URL`) | – (kötelező) | pl. `postgres://vela:jelszo@db:5432/vela` |
| `VELA_LISTEN` | `0.0.0.0:8080` | cím és port |
| `VELA_DATA_DIR` | `./data` | borítók, az első admin beállítókódja |
| `VELA_LIBRARY` | – | zenemappák `;`-vel vagy sortöréssel elválasztva; induláskor felveszi őket (az API-n is felvehetők) |
| `VELA_VIDEOS` | – | videoklip- és koncertmappák (mint a `VELA_LIBRARY`). A szerver a videót változatlanul adja; a hangsávot veszteségmentesen FLAC-ba vonja ki az adatmappába (`videohang/`), ezt a hangmotor játssza. A koncerteket a fájl fejezetei, vagy a MusicBrainz számlistája alapján (online metaadatok) számokra bontja. ffmpeg és ffprobe kell hozzá |
| `VELA_SCAN_AT` | `04:00` | a napi szkennelés helyi ideje, vagy `ki` |
| `VELA_SCAN_ON_START` | `igen` | szkenneljen-e induláskor (`igen` / `nem`) |
| `VELA_SCAN_THREADS` | a magok fele | ennyi mappát olvas egyszerre |
| `VELA_LOG` | `info` | naplózási szűrő (`tracing` EnvFilter), pl. `debug,sqlx=warn` |
| `VELA_NAME` | `Vela` | a szerver neve: a webes admin és az appok mutatják, a `/api/health` is visszaadja |
| `VELA_WEB_DIR` | – (a Docker-képben `/app/web`) | a webes admin lefordított fájljai (`admin-web/dist`); ha nincs megadva, csak az API fut |
| `VELA_FFMPEG` | a szerver melletti `ffmpeg` (vagy `ffmpeg/ffmpeg`), különben a `PATH`-ból | az ffmpeg útja az átkódoláshoz, vagy `ki` |
| `VELA_FFPROBE` | a `VELA_FFMPEG` mappájából, különben mint az ffmpeg | az ffprobe útja (videók adatai), vagy `ki` |
| `VELA_LRCLIB_URL` | `https://lrclib.net` | az LRCLIB címe (csak ha az admin bekapcsolta az online dalszövegeket) |
| `VELA_MUSICBRAINZ_URL` | `https://musicbrainz.org` | a MusicBrainz címe (csak ha az admin bekapcsolta az online metaadatokat) |
| `VELA_COVERART_URL` | `https://coverartarchive.org` | a Cover Art Archive címe a borítókhoz |
| `VELA_WIKIDATA_URL` | `https://www.wikidata.org` | a Wikidata címe (az előadók Wikipédia-cikkeinek kikereséséhez) |
| `VELA_WIKIPEDIA_URL` | `https://{lang}.wikipedia.org` | a Wikipédia címe az előadói leírásokhoz és képekhez (`{lang}`: `hu` vagy `en`) |
| `VELA_ANALYZER_TOKEN` | – (az adatmappa `analyzer-token` fájlja) | az elemző tokenje; ha nincs megadva, a szerver első induláskor elkészíti |
| `VELA_MDNS` | `igen` | hirdesse-e magát a helyi hálózaton (mDNS, `_vela._tcp`); Dockerben csak gazdagép-hálózattal működik |
| `VELA_UPDATE` | `igen` | keressen-e új szerververziót a GitHubon (a webes admin Frissítés oldala); `ki`: nem |
| `VELA_UPDATE_REPO` | `AdamZ11/Vela` | a kiadásokat adó GitHub-tároló |
| `VELA_UPDATER_URL` | – | Dockerben a frissítő segédtároló címe (`http://frissito:8090`), lásd `deploy/README.md` |
| `VELA_UPDATER_TOKEN` | – | a frissítő segédtároló közös titka |

## Futtatás fejlesztéshez

```powershell
docker compose -f deploy/compose.dev.yaml up -d
$env:VELA_DATABASE_URL = "postgres://vela:vela@127.0.0.1:5432/vela"
$env:VELA_LIBRARY = "E:\Zenetár"
cargo run -p vela-server --release
```

Windowson `127.0.0.1`-et írj, ne `localhost`-ot: a `localhost` először IPv6-on próbálkozik,
és minden kapcsolat 2 másodperccel lassabb lesz.

Az OpenAPI-leírás kiírása: `cargo run -p vela-server -- openapi`.

A webes admin a szerverről is kiszolgálható (`npm run build` az `admin-web/` mappában, majd
`$env:VELA_WEB_DIR = "D:\Projektek\Vela\admin-web\dist"`), fejlesztéshez viszont kényelmesebb
a Vite saját szervere: [`admin-web/README.md`](../admin-web/README.md).

## Tesztek

Az integrációs tesztekhez Postgres kell (a fejlesztői compose megfelel). A tesztek ideiglenes
adatbázisokat hoznak létre és törölnek; ha nincs megadva adatbázis, kihagyják magukat.

```powershell
$env:DATABASE_URL = "postgres://vela:vela@127.0.0.1:5432/vela"
cargo test -p vela-server
```

- **Új vagy módosított SQL-lekérdezés után** frissíteni kell az offline lekérdezésadatokat
  (ebből fordul a Docker-kép és a CI, adatbázis nélkül):
  `cargo sqlx prepare -- --all-targets` (a `server/` mappából, `DATABASE_URL`-lel).
- **API-változás után** frissíteni kell az `api/openapi.json` fájlt:
  `$env:VELA_UPDATE_OPENAPI = "1"; cargo test -p vela-server --test openapi`.
- Ha a szövegkulcsok képzése (`text::key`) változik, a meglévő adatbázison `force`
  újraszkennelés kell, hogy a kulcsok frissüljenek.
- Az átkódolás valódi tesztje csak akkor fut, ha van ffmpeg (`PATH` vagy `VELA_TEST_FFMPEG`);
  különben kihagyja magát. A helyi hálózati hirdetés tesztje hálózati csatolót kér, ezért
  kérésre fut: `cargo test -p vela-server --test mdns -- --ignored`.

## Docker

A kép a tároló gyökeréből épül (`docker build -f server/Dockerfile .`), a webes admin
felülettel együtt (külön Node-lépésben fordul, a kész fájlok az `/app/web` mappába kerülnek). A
telepítés leírása a [`deploy/`](../deploy/README.md) mappában van.
