# API

A szerver API-jának leírása: [`openapi.json`](openapi.json) (OpenAPI 3.1). Ebből készül majd a
Dart- és a TypeScript-kliens.

A fájl a szerver kódjából generálódik (utoipa), kézzel ne szerkeszd. Egy teszt figyeli, hogy
naprakész legyen; API-változás után így frissíthető:

```powershell
$env:VELA_UPDATE_OPENAPI = "1"; cargo test -p vela-server --test openapi
```

## Szabályok

- **Hitelesítés**: `Authorization: Bearer <token>`. Amíg nincs bejelentkezés, ez a szerver
  admin tokenje. Nyilvános csak a `/api/health` és a `/api/covers/{id}`.
- **Hibák**: mindig JSON, `{"error": {"code": "not_found", "message": "…"}}`. A `code` gépi
  azonosító, a `message` magyar, a felhasználónak megjeleníthető szöveg.
- **Mezőnevek**: camelCase. Az idők ISO 8601 (UTC), a hosszak ezredmásodpercben (`durationMs`).
- **Lapozás**: `limit` és `offset`; a válaszban `total` az összes találat száma.
- **Borítók**: az azonosító a kép tartalmának hash-e, ezért a válasz örökre gyorsítótárazható.
  Méret: `?size=128|256|512|1024` (ha az eredeti kisebb, azt adja).
- **Stream**: `/api/tracks/{id}/stream` az eredeti fájlt adja, `Range` kérésekkel (206); ha a
  fájl azóta eltűnt, `410 file_missing`.
