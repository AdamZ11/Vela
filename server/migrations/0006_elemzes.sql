-- Zeneelemzés: az elemző konténer (Essentia) tölti, a szerver osztja ki a munkát.
--
-- Két szakasz, külön verzióval: a jelfeldolgozás (tempó, ütemek, hangnem, hangosság, intro és
-- outro) gyors, a gépi tanulás (hangulat, műfaj, hasonlóság) lassú. Előbb az egész zenetár
-- az elsőn megy át, utána a másodikon. Ha az elemző új verziója jön, a régebbi eredmények
-- újra sorra kerülnek; ha a fájl megváltozik, mindkét szakasz.

CREATE EXTENSION IF NOT EXISTS vector;

CREATE TABLE track_analysis (
    track_id         bigint PRIMARY KEY REFERENCES tracks ON DELETE CASCADE,
    -- A fájl állapota az elemzéskor (ha a szkennelés mást lát, újra sorra kerül).
    file_size        bigint NOT NULL,
    modified_at      timestamptz NOT NULL,

    -- 1. szakasz: jelfeldolgozás.
    signal_version   int NOT NULL DEFAULT 0,
    signal_at        timestamptz,
    signal_error     text,
    signal_seconds   real,
    bpm              real,
    bpm_confidence   real,
    -- Az ütemek ideje másodpercben.
    beats            real[],
    key_tonic        text,
    key_scale        text,
    key_strength     real,
    camelot          text,
    -- EBU R128: integrált hangosság (LUFS), hangosságtartomány (LU), valódi csúcs (dBTP).
    loudness_lufs    real,
    loudness_range   real,
    true_peak_db     real,
    intro_end_ms     integer,
    outro_start_ms   integer,
    -- Csak az első 20 percet elemezte (nagyon hosszú szám).
    partial          boolean NOT NULL DEFAULT false,

    -- 2. szakasz: gépi tanulás.
    model_version    int NOT NULL DEFAULT 0,
    model_at         timestamptz,
    model_error      text,
    model_seconds    real,
    -- 0–1: energia (nyugodt → pörgős) és hangulat (borongós → derűs).
    energy           real,
    valence          real,
    danceability     real,
    -- {"happy": 0.8, "sad": 0.1, "relaxed": …, "aggressive": …, "party": …}
    moods            jsonb,
    -- A legvalószínűbb Discogs-stílusok: [{"genre": "Electronic", "style": "House", "score": 0.4}, …]
    genres           jsonb,
    -- Hasonlósági ujjlenyomat (Discogs-EffNet, kontrasztív számbeágyazás).
    embedding        vector(512)
);

CREATE INDEX track_analysis_embedding ON track_analysis USING hnsw (embedding vector_cosine_ops);

-- A kiosztott, még be nem fejezett munkák (egy idő után újra kioszthatók).
CREATE TABLE analysis_claims (
    track_id    bigint NOT NULL REFERENCES tracks ON DELETE CASCADE,
    stage       text NOT NULL,
    worker      text NOT NULL,
    claimed_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (track_id, stage)
);
