-- Lejátszási listák, kedvencek és lejátszási előzmények (mind felhasználónként).
--
-- A számokra az azonosítójukkal hivatkoznak: újraszkenneléskor az azonosító megmarad (a fájl
-- útja szerint frissül). Ha a fájl eltűnik a zenetárból, a hivatkozások is törlődnek.

CREATE TABLE playlists (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id     bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name        text NOT NULL,
    -- kisbetűs, ékezet nélküli alak: egy felhasználónak nem lehet két azonos nevű listája
    name_key    text NOT NULL,
    description text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, name_key)
);

-- A lista tételei. Ugyanaz a szám többször is szerepelhet; a sorrendet a position adja
-- (lehetnek benne hézagok, átrendezéskor újraszámozódik).
CREATE TABLE playlist_items (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    playlist_id  bigint NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    track_id     bigint NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    position     integer NOT NULL,
    added_at     timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX playlist_items_order ON playlist_items (playlist_id, position);
CREATE INDEX playlist_items_track ON playlist_items (track_id);

CREATE TABLE favorite_tracks (
    user_id     bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    track_id    bigint NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    created_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, track_id)
);
CREATE INDEX favorite_tracks_track ON favorite_tracks (track_id);

-- Albumok összevonásakor a kedvencek átkerülnek az összevont albumra.
CREATE TABLE favorite_albums (
    user_id     bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    album_id    bigint NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    created_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, album_id)
);
CREATE INDEX favorite_albums_album ON favorite_albums (album_id);

-- Lejátszások. Az app akkor jelenti, amikor egy számot nagyrészt meghallgattak (a felét,
-- vagy legalább 4 percet).
CREATE TABLE plays (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id      bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    track_id     bigint NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    played_at    timestamptz NOT NULL DEFAULT now(),
    -- ennyit hallgatott meg belőle
    played_ms    bigint,
    -- melyik eszközön (a munkamenet neve a lejátszáskor)
    device_name  text
);
CREATE INDEX plays_user ON plays (user_id, played_at DESC);
CREATE INDEX plays_track ON plays (track_id);
