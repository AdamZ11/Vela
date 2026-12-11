# Vela-szerver

Rust (axum) · PostgreSQL + pgvector · Docker (Debian/Ubuntu).

Feladatai: zenetár-szkennelés (helyi lemez és NAS), metaadatok, felhasználók,
streamelés (eredeti fájl byte-range kérésekkel, igény szerinti átkódolás), Connect (WebSocket),
dalszöveg (helyi források + LRCLIB), ajánló. A webes admin felületet is ez szolgálja ki.

## Amit most tud

- **Zenetár-szkennelés**: FLAC, WAV, AIFF, ALAC/M4A, MKA, DSF, DFF. Beolvassa a címkéket, a
  formátumot és a borítót. Induláskor, naponta egyszer (`VELA_SCAN_AT`) és kérésre fut.
- **Albumok és verziók**: minden kiadásmappa egy albumverzió. Az azonos című és előadójú
  albumokat a „Javításra vár” lista jelzi, és egy kéréssel egy album verzióivá vonhatók össze
  (A/B váltáshoz).
- **Zenetár-API**: albumok, előadók, számok, keresés (ékezet- és írásjel-független), borítók
  több méretben, „Javításra vár” lista.
- **Stream**: az eredeti fájl, byte-range kérésekkel (tekeréshez).
- **Felhasználók és bejelentkezés**: admin és hallgató szerep. Az admin hoz létre fiókot
  ideiglenes jelszóval, amit az első belépéskor le kell cserélni. Eszközönként külön,
  visszavonható munkamenet: az appok `Bearer` tokent kapnak, a webes admin HttpOnly sütit.
  Csak a `/api/health`, a borítók, az első beállítás és a belépés nyilvános.

Még nincs benne: MP3/AAC, átkódolás, fájlfigyelés (a változást a napi vagy a kézi szkennelés
veszi észre), elemző.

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

## Beállítások (környezeti változók)

| Változó | Alapérték | Leírás |
|---|---|---|
| `VELA_DATABASE_URL` (vagy `DATABASE_URL`) | – (kötelező) | pl. `postgres://vela:jelszo@db:5432/vela` |
| `VELA_LISTEN` | `0.0.0.0:8080` | cím és port |
| `VELA_DATA_DIR` | `./data` | borítók, az első admin beállítókódja |
| `VELA_LIBRARY` | – | zenemappák `;`-vel vagy sortöréssel elválasztva; induláskor felveszi őket (az API-n is felvehetők) |
| `VELA_SCAN_AT` | `04:00` | a napi szkennelés helyi ideje, vagy `ki` |
| `VELA_SCAN_ON_START` | `igen` | szkenneljen-e induláskor (`igen` / `nem`) |
| `VELA_SCAN_THREADS` | a magok fele | ennyi mappát olvas egyszerre |
| `VELA_LOG` | `info` | naplózási szűrő (`tracing` EnvFilter), pl. `debug,sqlx=warn` |
| `VELA_NAME` | `Vela` | a szerver neve: a webes admin és az appok mutatják, a `/api/health` is visszaadja |
| `VELA_WEB_DIR` | – (a Docker-képben `/app/web`) | a webes admin lefordított fájljai (`admin-web/dist`); ha nincs megadva, csak az API fut |

## Futtatás fejlesztéshez

```powershell
docker compose -f deploy/compose.dev.yaml up -d
$env:VELA_DATABASE_URL = "postgres://vela:vela@127.0.0.1:5432/vela"
$env:VELA_LIBRARY = "D:\Zene"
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

## Docker

A kép a tároló gyökeréből épül (`docker build -f server/Dockerfile .`), a webes admin
felülettel együtt (külön Node-lépésben fordul, a kész fájlok az `/app/web` mappába kerülnek). A
telepítés leírása a [`deploy/`](../deploy/README.md) mappában van.
