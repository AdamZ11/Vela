# API

A szerver API-jának leírása: [`openapi.json`](openapi.json) (OpenAPI 3.1). Ebből készülnek a
webes admin TypeScript-típusai (`admin-web/src/api/schema.ts`, `npm run gen:api`; a CI
ellenőrzi, hogy naprakészek), később a Dart-kliens is.

A fájl a szerver kódjából generálódik (utoipa), kézzel ne szerkeszd. Egy teszt figyeli, hogy
naprakész legyen; API-változás után így frissíthető:

```powershell
$env:VELA_UPDATE_OPENAPI = "1"; cargo test -p vela-server --test openapi
```

## Szabályok

- **Hitelesítés**: bejelentkezés a `POST /api/auth/login` végponton. Az appok (`"kind": "app"`)
  a válaszban kapják a tokent, és `Authorization: Bearer <token>` fejlécben küldik; a webes
  admin (`"kind": "web"`) HttpOnly sütit kap (`vela_session`). Nyilvános: `/api/health`,
  `/api/covers/{id}`, `/api/setup`, `/api/auth/login`.
- **Jogosultság**: `401 unauthorized` – nincs vagy lejárt a munkamenet; `403 forbidden` –
  admin kell hozzá; `403 password_change_required` – ideiglenes jelszóval belépve előbb a
  `POST /api/me/password` kell.
- **Hibák**: mindig JSON, `{"error": {"code": "not_found", "message": "…"}}`. A `code` gépi
  azonosító, a `message` magyar, a felhasználónak megjeleníthető szöveg.
- **Mezőnevek**: camelCase. Az idők ISO 8601 (UTC), a hosszak ezredmásodpercben (`durationMs`).
- **Lapozás**: `limit` és `offset`; a válaszban `total` az összes találat száma.
- **Borítók**: az azonosító a kép tartalmának hash-e, ezért a válasz örökre gyorsítótárazható.
  Méret: `?size=128|256|512|1024` (ha az eredeti kisebb, azt adja).
- **Stream**: `/api/tracks/{id}/stream` az eredeti fájlt adja, `Range` kérésekkel (206); ha a
  fájl azóta eltűnt, `410 file_missing`.
