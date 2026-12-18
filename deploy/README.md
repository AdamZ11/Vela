# Telepítés

docker compose a szerverhez és a PostgreSQL-hez (később az elemzőhöz is).
Távoli elérés: csak VPN-en (Tailscale / WireGuard); a szerver portját ne nyisd ki az internet
felé.

> **A forrás letöltése nélkül?** A [`minta`](minta/) mappában egy önálló `compose.yaml` és `.env`
> van: két fájl letöltése után a Docker a GitHubról építi a szervert, az adatok pedig egy látható
> `adatok` mappába kerülnek. Lépésenként: [`minta/README.md`](minta/README.md).

## Első indítás

Debian/Ubuntu gépen, Dockerrel és a compose bővítménnyel:

```sh
git clone https://github.com/AdamZ11/Vela.git
cd Vela/deploy
cp .env.example .env
nano .env                     # zenei mappa, adatbázis-jelszó
docker compose up -d --build
```

Kész képpel (nem kell fordítani; a szerver Docker-képe a GitHubon van):

```sh
docker compose pull server
docker compose up -d
```

Egy adott verzió: `VELA_VERSION=0.1.0` a `.env`-ben. Az elemző (`analyzer`) képe mindig helyben
épül.

- A szerver a `http://<gép-címe>:8080` címen érhető el (`VELA_PORT`); böngészőben ugyanitt van
  a webes admin felület.
- Indulás után azonnal szkennel, utána naponta `VELA_SCAN_AT`-kor.
- **Első admin**: nyisd meg a címet a böngészőben. Az első beállításhoz a szerver
  beállítókódját kéri, ezt a szerver a naplóba írja, és így is kiolvasható:
  `docker compose exec server cat /data/setup-code`.
- A többi felhasználót a webes adminban hozod létre (Felhasználók → Új felhasználó). A
  hallgatók az appokban lépnek be; a webes felület csak adminoknak szól.
- **Elfelejtett jelszó**: `docker compose exec server vela-server reset-password <név>`.
- Állapot: `curl http://localhost:8080/api/health`, napló: `docker compose logs -f server`.

## Felismerés a helyi hálózaton (mDNS)

Az appok belépőképernyője magától megtalálja a szervert, ha az hirdeti magát a hálózaton. A
Docker saját hálózatából ez nem jut ki, ezért ehhez a szerver a gép hálózatán fut (csak
Linuxon):

```sh
docker compose -f compose.yaml -f compose.lan.yaml up -d --build
```

vagy a `.env` fájlban: `COMPOSE_FILE=compose.yaml:compose.lan.yaml`. Enélkül is minden működik,
csak az appokban a szerver címét kézzel kell megadni (`http://<gép-címe>:8080`).

## Átkódolás

A kép tartalmazza az ffmpeget (saját, csak LGPL-es build, lásd `tools/ffmpeg`): mobilneten az
appok kérhetnek FLAC 16 bites vagy Opus változatot. Otthoni hálózaton mindig az eredeti fájl megy.

## Zeneelemzés

Az `analyzer` konténer (Essentia) minden számot elemez: tempó és ütemek, hangnem (Camelot),
hangosság (EBU R128), intro és outro, energia, hangulat, táncolhatóság, műfaj, valamint egy
hasonlósági ujjlenyomat az ajánlásokhoz. Két szakaszban dolgozik: előbb a gyors jelfeldolgozás
fut végig a zenetáron, utána a lassabb gépi tanulás. Egy szám elemzése egy magon néhány
másodperc; az állapotot, a becsült hátralévő időt és a zenetár térképét a webes admin
**Zeneelemzés** oldala mutatja.

- Alacsony prioritással fut. Amíg valaki zenét hallgat, nem áll meg, csak lassít: egyszerre
  egy számot elemez. Az adminban szüneteltethető, vagy korlátozható éjszakára (01–06 óra).
- Párhuzamosan a magok felén (legfeljebb 8 számon) dolgozik, és amint egy szám kész, jön a
  következő; ezt a `VELA_ANALYZER_THREADS` állítja. Egy elemzés kb. 0,5–1 GB memóriát használ.
- A zenei mappát nem látja: a fájlokat a szerver API-ján kéri el, a saját tokenjével, amelyet a
  szerver az adatmappájába ír (`analyzer-token`); más gépen futtatva ezt a `VELA_ANALYZER_TOKEN`
  változóban kell megadni.
- Csak x86-64 (amd64) gépen fut. Ha nem kell, indítás után: `docker compose stop analyzer`.

Az Essentia az AGPL-3.0 licenc alatt áll, a modellek (MTG – Universitat Pompeu Fabra) a
CC BY-NC-SA 4.0 alatt: nem kereskedelmi célra használhatók. A modellek nincsenek a képfájlban,
első induláskor tölti le őket (kb. 45 MB) a `models` kötetbe.

## Frissítés

```sh
git pull
docker compose up -d --build
```

Az adatbázis-séma frissítése (migráció) induláskor magától lefut.

A kész képpel (forrás nélkül):

```sh
docker compose pull server && docker compose up -d
```

## Frissítés az adminból

A webes admin **Frissítés** oldala mutatja a futó és a legújabb szerververziót (a GitHub-kiadások
közül), a kiadási jegyzettel. A szerver óránként legfeljebb egyszer nézi meg (induláskor és 12
óránként magától is); `VELA_UPDATE=ki` esetén egyáltalán nem. Dockerben kétféleképpen frissülhet:

**Kézzel (alapból).** Az oldal a parancsot mutatja; a gépen, ebben a mappában:

```sh
docker compose pull server && docker compose up -d
```

**Egy gombnyomással, a frissítő segédtárolóval.** A `frissito` szolgáltatás (ugyanaz a kép,
`vela-server frissito`) a Docker-foglalaton át letölti az új képet, a régi beállításaival létrehoz
egy új szervertárolót, leállítja és lecseréli a régit, majd megvárja, hogy az új verzió
válaszoljon. Ha nem indul el, visszaállítja a régit.

1. A `.env`-ben adj meg egy tokent (a szerver és a frissítő ugyanezt kapja):
   `VELA_UPDATER_TOKEN=` után az `openssl rand -hex 32` kimenete.
2. Indítás a profillal:

   ```sh
   docker compose --profile frissito up -d
   ```

> **Biztonság.** A frissítő megkapja a `/var/run/docker.sock`-ot, ami a gépen **rendszergazdai
> (root) joggal egyenértékű**: aki a frissítőt irányítja, a gépen bármit futtathat. Ezért a
> frissítő csak a compose belső hálózatán figyel (nincs kinyitott portja), minden kéréshez a
> tokent kéri, és csak a szerver saját képét (`ghcr.io/adamz11/vela-server`) telepíti. Ha ezt a
> kockázatot nem vállalod, maradj a kézi frissítésnél. A tokent kezeld jelszóként.

**Rögzített verzió.** Ha a `.env`-ben `VELA_VERSION=x.y.z` áll, az adminból indított frissítés után
írd át az új verzióra (vagy töröld, hogy a legújabb legyen), különben a következő
`docker compose up -d` a régi verziót indítja újra. Alapból (`latest`) a frissítő a `latest`
címkét is az új képre állítja, így ez nem gond.

Docker nélkül (Windows, Linux x86-64) a szerver maga tölti le a kiadás csomagját, ellenőrzi az
ellenőrzőösszeget, kicseréli a programot (és a mellette lévő `web` mappát), majd újraindul. Ehhez
a szervert futtató felhasználónak írnia kell a program mappáját.

## Adatok

| Kötet | Tartalom |
|---|---|
| `db` | az adatbázis (zenetár, felhasználók, listák, kedvencek, lejátszási előzmények) |
| `data` | borítók és bélyegképek, az első admin beállítókódja (amíg nincs felhasználó), az elemző tokenje |
| `models` | a zeneelemzés modelljei (újra letölthetők) |

A zenei mappát a szerver csak olvassa (`:ro`), semmit nem ír bele.

Mentés: `docker compose exec db pg_dump -U vela vela > vela.sql`. A borítók egy szkenneléssel
újra előállnak, így a `data` kötetet nem kötelező menteni.

## Fejlesztői adatbázis

A [`compose.dev.yaml`](compose.dev.yaml) csak egy Postgrest indít a saját gépen
(`127.0.0.1:5432`), a szerver fejlesztéséhez és tesztjeihez.
