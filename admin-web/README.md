# Webes admin

A Vela admin felülete: zenemappák és szkennelés, javításra váró tételek (duplikátumok
összevonása, hiányzó borítók és adatok, olvashatatlan fájlok), felhasználók és eszközök, saját
fiók. Csak adminoknak szól. Ha egy hallgató itt lép be, üzenetet kap (az appokban hallgathat
zenét), és a felület azonnal kilépteti.

React 19 · Vite · TypeScript · TanStack Query. Útválasztó-könyvtár és UI-készlet nincs: a pár
oldalt egy kis saját útválasztó kezeli, a stílus saját CSS a design tokenekkel
(`design/tokens/build/vela-tokens.css`). A szövegek a `src/i18n/hu.ts` fájlban vannak.

A szerver szolgálja ki, ugyanarról a címről, mint az API (`VELA_WEB_DIR`); a Docker-képben
benne van. A bejelentkezés HttpOnly süti (`vela_session`), ezért a felület és az API mindig
ugyanarról az eredetről jön.

## Fejlesztés

Node 22.12 vagy újabb kell (a 24 LTS ajánlott).

```powershell
npm ci
npm run dev
```

A `npm run dev` a <http://localhost:5173> címen indul, és az `/api` kéréseket a helyben futó
szerverhez küldi (`http://127.0.0.1:8080`, más cím: `$env:VELA_DEV_SERVER`). A szerver
indítása: [`server/README.md`](../server/README.md).

| Parancs | |
|---|---|
| `npm run check` | típusellenőrzés, tesztek, fordítás (a CI ezeket és az API-típusokat ellenőrzi) |
| `npm test` | tesztek (Vitest, jsdom, Testing Library) |
| `npm run build` | fordítás a `dist/` mappába |
| `npm run gen:api` | az API-típusok (`src/api/schema.ts`) újragenerálása az `api/openapi.json` fájlból |

API-változás után a `npm run gen:api` kell; a CI ellenőrzi, hogy a `schema.ts` naprakész.

A lefordított felület a szerverrel így próbálható ki (a `dist/` nem kerül verziókezelésbe):

```powershell
npm run build
$env:VELA_WEB_DIR = "$PWD\dist"
```

## Felépítés

| Mappa | |
|---|---|
| `src/api` | API-kliens, a lekérdezések és módosítások (`queries.ts`), a generált típusok |
| `src/pages` | oldalak: Áttekintés, Zenetár, Metaadatok, Javításra vár, Felhasználók, Beállítások, Saját fiók, belépés |
| `src/components` | közös elemek: ablak, fiók, mezők, felugró üzenet („sziget”), mozgó elemek |
| `src/lib` | formázás, ellenőrzés, útválasztás, animációs segédek |

## Tervek és mozgás

A felület a jóváhagyott terveket követi: [`design/tervek/webes-admin-1.0.html`](../design/tervek/webes-admin-1.0.html)
(oldalak), [`ertesitesek-otletek.html`](../design/tervek/ertesitesek-otletek.html) (felugró
üzenet: B, mezőhiba: 7) és [`animaciok-otletek.html`](../design/tervek/animaciok-otletek.html)
(animációk).

- **Tempó**: visszafogott, rövid mozgások, rugózás nélkül. Az időtartamok szorzója a
  `src/lib/motion.ts` `K` értéke és a CSS `--k` változója; a kettő együtt változzon.
- **Csökkentett mozgás**: ha a rendszer kéri (`prefers-reduced-motion`), minden azonnal a
  helyére kerül.
- **Kilépő animációk** (ablak bezárása, eltűnő kártya): Web Animations API. A tesztkörnyezetben
  (jsdom) nincs ilyen, ott minden azonnal megtörténik.
