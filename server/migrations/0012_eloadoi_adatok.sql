-- Előadói adatok az internetről (MusicBrainz, Wikipédia), előadónként egyszer letöltve.
--
-- `found = false`: a szerver kereste, de nem talált megbízható egyezést; egy idő múlva újra
-- próbálja. A kép a borítótárba kerül (`image` = borítóazonosító).
CREATE TABLE artist_info (
    artist_id           bigint PRIMARY KEY REFERENCES artists(id) ON DELETE CASCADE,
    found               boolean NOT NULL,
    musicbrainz_id      text,
    kind                text,
    country             text,
    area                text,
    begin_year          integer,
    end_year            integer,
    genres              text[] NOT NULL DEFAULT '{}',
    description         text,
    description_lang    text,
    wikipedia_url       text,
    image               text,
    fetched_at          timestamptz NOT NULL DEFAULT now()
);
