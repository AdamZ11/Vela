-- A webes adminban javított album- és számadatok. A szerver a zenei mappába nem ír: a javítás
-- itt van, és minden szkennelés után rákerül a fájlokból olvasott adatokra.
--
-- `fields`: csak a javított mezők (pl. {"genre": "Jazz", "label": null}); ami nincs benne, az
-- a fájlok szerint marad. A null érték azt jelenti, hogy a mezőt szándékosan üresre állították.
CREATE TABLE album_edits (
    album_id    bigint PRIMARY KEY REFERENCES albums(id) ON DELETE CASCADE,
    fields      jsonb NOT NULL DEFAULT '{}',
    updated_at  timestamptz NOT NULL DEFAULT now(),
    updated_by  bigint REFERENCES users(id) ON DELETE SET NULL
);

CREATE TABLE track_edits (
    track_id    bigint PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    fields      jsonb NOT NULL DEFAULT '{}',
    updated_at  timestamptz NOT NULL DEFAULT now()
);
