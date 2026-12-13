-- A webes adminban állítható szerverbeállítások: kulcsonként egy JSON-érték.
CREATE TABLE server_settings (
    key         text PRIMARY KEY,
    value       jsonb NOT NULL,
    updated_at  timestamptz NOT NULL DEFAULT now()
);

-- Az online (LRCLIB) dalszöveg-keresés eredménye számonként, hogy ne kérdezzük újra.
-- A helyi szövegeket (.lrc a szám mellett, beágyazott címke) nem tároljuk: azokat
-- minden kéréskor a fájlból olvassuk, így a módosításuk azonnal látszik.
CREATE TABLE track_lyrics (
    track_id      bigint PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    -- Talált-e szöveget; ha nem, a checked_at után egy idő múlva újra próbálja.
    found         boolean NOT NULL,
    -- Időzített szöveg LRC-ben, és/vagy sima szöveg.
    synced        text,
    plain         text,
    instrumental  boolean NOT NULL DEFAULT false,
    checked_at    timestamptz NOT NULL DEFAULT now()
);
