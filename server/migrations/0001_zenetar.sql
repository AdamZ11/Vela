-- A zenetár: figyelt mappák, előadók, albumok és verzióik, számok, szkennelések.
--
-- Album és verzió: egy album (pl. „Back in Black”) több verzióban is meglehet (CD-rip,
-- 24/96 remaster), ezek mappánként külön verziók. Szkenneléskor minden új kiadás saját
-- albumot kap; az azonos című és előadójú albumokat a „Javításra vár” lista duplikátumként
-- mutatja, és az admin vonja össze őket egy album verzióivá. Az album adatai (cím, előadó,
-- év…) a legkorábban hozzáadott verzióéi.
--
-- A *_key oszlopok kisbetűs, ékezet nélküli szövegek (a szerver állítja elő): ezekkel
-- azonosít és keres, ékezetfüggetlenül.

CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TABLE library_folders (
    id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    path            text NOT NULL UNIQUE,
    created_at      timestamptz NOT NULL DEFAULT now(),
    last_scan_at    timestamptz,
    -- Az utolsó szkennelés hibája (pl. a mappa nem elérhető), ha volt.
    last_scan_error text
);

-- Egy szkennelés. Az azonosítója egyben a „generáció”: a kiadás mappája ezzel jelöli, hogy
-- az utolsó szkenneléskor még megvolt.
CREATE TABLE scans (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- NULL = minden mappa.
    folder_id     bigint REFERENCES library_folders(id) ON DELETE SET NULL,
    forced        boolean NOT NULL DEFAULT false,
    started_at    timestamptz NOT NULL DEFAULT now(),
    finished_at   timestamptz,
    -- running | done | stopped | failed
    status        text NOT NULL DEFAULT 'running',
    files_seen    integer NOT NULL DEFAULT 0,
    files_read    integer NOT NULL DEFAULT 0,
    files_failed  integer NOT NULL DEFAULT 0,
    error         text
);

CREATE TABLE artists (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name        text NOT NULL,
    name_key    text NOT NULL UNIQUE,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX artists_search ON artists USING gin (name_key gin_trgm_ops);

-- Az album csak összefogja a verzióit.
CREATE TABLE albums (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE album_versions (
    id                      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    album_id                bigint NOT NULL REFERENCES albums(id),
    folder_id               bigint NOT NULL REFERENCES library_folders(id) ON DELETE CASCADE,
    -- A kiadás mappája. Több lemeznél (CD1, CD2 almappák) a szülőmappa.
    dir                     text NOT NULL,
    -- Egy mappán belül ez választja szét az albumokat (albumcím + albumelőadó-címke).
    group_key               text NOT NULL,
    title                   text NOT NULL,
    title_key               text NOT NULL,
    artist_id               bigint NOT NULL REFERENCES artists(id),
    year                    integer,
    genre                   text,
    label                   text,
    catalog_number          text,
    musicbrainz_release_id  text,
    -- A legjobb minőségű szám adatai.
    codec                   text NOT NULL,
    sample_rate             integer NOT NULL,
    bits                    integer,
    dsd                     boolean NOT NULL,
    channels                integer NOT NULL,
    -- dsd | hires | cd
    quality                 text NOT NULL,
    track_count             integer NOT NULL,
    duration_ms             bigint NOT NULL,
    total_bytes             bigint NOT NULL,
    -- Borító: a kép tartalmának hash-e (a fájl a szerver adatmappájában), honnan való
    -- (embedded | folder), a mappabeli fájl neve, a mérete.
    cover_hash              text,
    cover_source            text,
    cover_file              text,
    cover_width             integer,
    cover_height            integer,
    -- A mappa tartalmának ujjlenyomata: ha nem változott, a szkennelés nem olvassa újra.
    fingerprint             text NOT NULL,
    seen_scan               bigint NOT NULL,
    search_key              text NOT NULL,
    created_at              timestamptz NOT NULL DEFAULT now(),
    updated_at              timestamptz NOT NULL DEFAULT now(),
    UNIQUE (dir, group_key)
);
CREATE INDEX album_versions_album ON album_versions (album_id);
CREATE INDEX album_versions_artist ON album_versions (artist_id);
CREATE INDEX album_versions_folder ON album_versions (folder_id, seen_scan);
CREATE INDEX album_versions_duplicates ON album_versions (title_key, artist_id);
CREATE INDEX album_versions_search ON album_versions USING gin (search_key gin_trgm_ops);

CREATE TABLE tracks (
    id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version_id      bigint NOT NULL REFERENCES album_versions(id) ON DELETE CASCADE,
    path            text NOT NULL UNIQUE,
    file_size       bigint NOT NULL,
    modified_at     timestamptz NOT NULL,
    title           text NOT NULL,
    -- Az előadó, ahogy a címkében van („X feat. Y” is); az artist_id ennek a normalizált alakja.
    artist          text,
    artist_id       bigint REFERENCES artists(id),
    track_no        integer,
    disc_no         integer,
    year            integer,
    genre           text,
    duration_ms     bigint,
    codec           text NOT NULL,
    sample_rate     integer NOT NULL,
    bits            integer,
    channels        integer NOT NULL,
    dsd             boolean NOT NULL,
    quality         text NOT NULL,
    -- Van-e a fájlban címke (a DFF-ben gyakran nincs).
    tagged          boolean NOT NULL,
    search_key      text NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX tracks_version ON tracks (version_id, disc_no, track_no);
CREATE INDEX tracks_artist ON tracks (artist_id);
CREATE INDEX tracks_search ON tracks USING gin (search_key gin_trgm_ops);

-- A szkenneléskor olvashatatlan fájlok (sérült, ismeretlen formátum).
CREATE TABLE scan_problems (
    path        text PRIMARY KEY,
    folder_id   bigint NOT NULL REFERENCES library_folders(id) ON DELETE CASCADE,
    -- A kiadás mappája (ugyanaz, mint az album_versions.dir).
    dir         text NOT NULL,
    message     text NOT NULL,
    seen_at     timestamptz NOT NULL DEFAULT now()
);

-- A minőség sorrendje (a legjobb verzió kiválasztásához): DSD > Hi-Res > CD.
CREATE FUNCTION quality_rank(quality text) RETURNS integer
    LANGUAGE sql IMMUTABLE PARALLEL SAFE
    RETURN CASE quality WHEN 'dsd' THEN 3 WHEN 'hires' THEN 2 ELSE 1 END;

-- Az albumok a listákhoz: az adataik a legkorábbi verzióból, a formátum a legjobb
-- verzióból, a borító a legjobb verzióé (ha annak nincs, az első borítós verzióé).
CREATE VIEW album_overview AS
SELECT a.id,
       a.created_at,
       p.title,
       p.title_key,
       p.artist_id,
       ar.name AS artist_name,
       ar.name_key AS artist_key,
       p.year,
       p.genre,
       b.id AS best_version_id,
       b.codec,
       b.sample_rate,
       b.bits,
       b.dsd,
       b.channels,
       b.quality,
       b.track_count,
       b.duration_ms,
       COALESCE(b.cover_hash,
                (SELECT c.cover_hash FROM album_versions c
                 WHERE c.album_id = a.id AND c.cover_hash IS NOT NULL ORDER BY c.id LIMIT 1)) AS cover,
       (SELECT count(*) FROM album_versions c WHERE c.album_id = a.id) AS version_count
FROM albums a
JOIN LATERAL (SELECT * FROM album_versions v WHERE v.album_id = a.id ORDER BY v.id LIMIT 1) p ON true
JOIN LATERAL (SELECT * FROM album_versions v WHERE v.album_id = a.id
              ORDER BY quality_rank(v.quality) DESC, v.sample_rate DESC, v.bits DESC NULLS LAST, v.id
              LIMIT 1) b ON true
JOIN artists ar ON ar.id = p.artist_id;
