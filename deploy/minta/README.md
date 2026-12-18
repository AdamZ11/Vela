# Vela Dockerben, a GitHubról – minta

Ehhez nem kell letölteni a forráskódot: elég két fájl ebből a mappából. A Docker a GitHubról
tölti le és helyben építi a szervert és a zeneelemzőt, az adatok pedig a mappa `adatok`
almappájába kerülnek, így látszanak és egyben menthetők.

## A mappa felépítése

```text
vela/                     ← bárhol lehet, pl. /srv/vela vagy D:\Vela
├── compose.yaml          ← innen: deploy/minta/compose.yaml
├── .env                  ← innen: deploy/minta/.env.example, kitöltve
├── adatok/
│   ├── db/               ← az adatbázis (zenetár, felhasználók, listák, kedvencek, előzmények)
│   ├── szerver/          ← borítók, bélyegképek, első beállítókód, az elemző tokenje
│   └── modellek/         ← a zeneelemző modelljei (~45 MB, első induláskor tölti le)
└── videok/               ← csak ha nincs külön videómappa (VELA_VIDEO_DIR)

/srv/zene                 ← a zenéd, bárhol a gépen (VELA_MUSIC_DIR); a szerver csak olvassa
```

## Telepítés (Linux)

Dockerrel és a compose bővítménnyel (Debian/Ubuntu: `apt install docker.io docker-compose-v2`):

```sh
mkdir -p /srv/vela && cd /srv/vela
curl -fsSLO https://raw.githubusercontent.com/AdamZ11/Vela/main/deploy/minta/compose.yaml
curl -fsSL -o .env https://raw.githubusercontent.com/AdamZ11/Vela/main/deploy/minta/.env.example

# Az adatmappák; a szerver és az elemző a 10001-es felhasználóval fut, ezért az övé legyen.
mkdir -p adatok/db adatok/szerver adatok/modellek videok
sudo chown 10001:10001 adatok/szerver adatok/modellek

nano .env          # VELA_MUSIC_DIR (a zenei mappa) és VELA_DB_PASSWORD (openssl rand -hex 24)
docker compose up -d --build
```

Az első indítás 10–20 perc, mert a Docker megépíti a szervert (Rust, webes admin, ffmpeg) és
az elemzőt. Utána:

- A szerver és a webes admin: `http://<gép-címe>:8080` (`VELA_PORT`).
- **Első admin**: nyisd meg a címet böngészőben; a beállítókódot így olvasod ki:
  `docker compose exec server cat /data/setup-code`.
- A hallgatókat a webes adminban veszed fel (Felhasználók → Új felhasználó); ők az appokban
  lépnek be.
- Állapot: `docker compose ps`, napló: `docker compose logs -f server`.

## Windowson (Docker Desktop)

Ugyanígy, PowerShellben:

```powershell
mkdir D:\Vela; cd D:\Vela
curl.exe -fsSLO https://raw.githubusercontent.com/AdamZ11/Vela/main/deploy/minta/compose.yaml
curl.exe -fsSL -o .env https://raw.githubusercontent.com/AdamZ11/Vela/main/deploy/minta/.env.example
mkdir adatok\db, adatok\szerver, adatok\modellek, videok
notepad .env       # pl. VELA_MUSIC_DIR=D:/Zene (perjellel)
docker compose up -d --build
```

Windowson a `chown` nem kell.

## Frissítés

```sh
cd /srv/vela
docker compose up -d --build
```

A Docker újra letölti a `main` ág legújabb állapotát, és csak a megváltozott részeket építi
újra. Az adatbázis-séma frissítése induláskor magától lefut. Rögzített változathoz a `.env`-ben
`VELA_REF=server-v0.1.0` (egy kiadás címkéje).

## Mentés

Állítsd le, mentsd az `adatok` mappát (és a `.env`-et), majd indítsd újra:

```sh
docker compose stop
tar czf vela-mentes-$(date +%F).tar.gz adatok .env
docker compose start
```

## Jó tudni

- A zenei és a videómappát a szerver **csak olvassa**.
- Távoli elérés csak VPN-en át (Tailscale / WireGuard); a portot ne nyisd ki az internet felé.
- A zeneelemző csak x86-64 (amd64) gépen fut. Ha nem kell: töröld az `analyzer` részt a
  `compose.yaml`-ből, vagy `docker compose stop analyzer`.
- Az appok automatikus szerverkeresése (mDNS) és a frissítés az adminból a teljes telepítésben
  van: lásd [`deploy/README.md`](../README.md).
