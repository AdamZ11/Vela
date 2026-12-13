-- Videoklipek és koncertfelvételek.
--
-- A videók külön mappákból jönnek (VELA_VIDEOS, vagy az adminból felvéve). A fájlt a szerver
-- nem módosítja; a lejátszáshoz a hangsávot kivonja az adatmappába (változatlanul, ha a
-- hangmotor ismeri a kodekjét, különben veszteségmentes FLAC-ba), mert a hangot a Vela
-- hangmotorja játssza (bit-perfect), a kép ehhez igazodik.

CREATE TABLE video_folders (
    id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    path            text NOT NULL UNIQUE,
    created_at      timestamptz NOT NULL DEFAULT now(),
    last_scan_at    timestamptz,
    last_scan_error text
);

CREATE TABLE videos (
    id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    folder_id       bigint NOT NULL REFERENCES video_folders(id) ON DELETE CASCADE,
    path            text NOT NULL UNIQUE,
    file_size       bigint NOT NULL,
    modified_at     timestamptz NOT NULL,
    title           text NOT NULL,
    -- Az előadó, ahogy a címkében vagy a fájlnévben van; az artist_id a zenetár előadója, ha
    -- van ilyen nevű.
    artist          text,
    artist_id       bigint REFERENCES artists(id) ON DELETE SET NULL,
    year            integer,
    -- klip | koncert
    kind            text NOT NULL DEFAULT 'klip',
    duration_ms     bigint NOT NULL DEFAULT 0,
    container       text NOT NULL,
    video_codec     text,
    width           integer,
    height          integer,
    fps             double precision,
    -- NULL = SDR; hdr10 | hlg | dolby-vision
    hdr             text,
    audio_codec     text,
    audio_rate      integer,
    audio_bits      integer,
    audio_channels  integer,
    -- A poszter a borítótárban (covers), ha van.
    poster          text,
    -- A kivont hangsáv az adatmappában (relatív útvonal), és az állapota:
    -- varakozik | kesz | hiba
    audio_path      text,
    audio_state     text NOT NULL DEFAULT 'varakozik',
    audio_error     text,
    -- Honnan vannak a fejezetek: fajl | musicbrainz | kezi; NULL = nincsenek.
    chapters_source text,
    chapters_error  text,
    created_at      timestamptz NOT NULL DEFAULT now(),
    -- Az utolsó szkennelés, amelyben megvolt (a többi törlődik).
    seen_scan       bigint NOT NULL DEFAULT 0
);
CREATE INDEX videos_artist ON videos (artist_id);
CREATE INDEX videos_title_search ON videos USING gin (lower(title) gin_trgm_ops);

-- Egy koncertfelvétel számai (vagy egy klip fejezetei).
CREATE TABLE video_chapters (
    video_id    bigint NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
    idx         integer NOT NULL,
    start_ms    bigint NOT NULL,
    end_ms      bigint NOT NULL,
    title       text NOT NULL,
    -- A zenetár száma, ha megvan (ugyanaz az előadó, ugyanaz a cím).
    track_id    bigint REFERENCES tracks(id) ON DELETE SET NULL,
    PRIMARY KEY (video_id, idx)
);
