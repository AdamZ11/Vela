# Telepítés

docker compose a szerverhez és a PostgreSQL-hez (később az elemzőhöz is).
Távoli elérés: csak VPN-en (Tailscale / WireGuard); a szerver portját ne nyisd ki az internet
felé.

## Első indítás

Debian/Ubuntu gépen, Dockerrel és a compose bővítménnyel:

```sh
git clone https://github.com/AdamZ11/Vela.git
cd Vela/deploy
cp .env.example .env
nano .env                     # zenei mappa, adatbázis-jelszó
docker compose up -d --build
```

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

A kép tartalmazza az ffmpeget (Debian-csomag): mobilneten az appok kérhetnek FLAC 16 bites vagy
Opus változatot. Otthoni hálózaton mindig az eredeti fájl megy.

## Frissítés

```sh
git pull
docker compose up -d --build
```

Az adatbázis-séma frissítése (migráció) induláskor magától lefut.

## Adatok

| Kötet | Tartalom |
|---|---|
| `db` | az adatbázis (zenetár, felhasználók, listák, kedvencek, lejátszási előzmények) |
| `data` | borítók és bélyegképek, az első admin beállítókódja (amíg nincs felhasználó) |

A zenei mappát a szerver csak olvassa (`:ro`), semmit nem ír bele.

Mentés: `docker compose exec db pg_dump -U vela vela > vela.sql`. A borítók egy szkenneléssel
újra előállnak, így a `data` kötetet nem kötelező menteni.

## Fejlesztői adatbázis

A [`compose.dev.yaml`](compose.dev.yaml) csak egy Postgrest indít a saját gépen
(`127.0.0.1:5432`), a szerver fejlesztéséhez és tesztjeihez.
