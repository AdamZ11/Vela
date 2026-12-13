-- MQA: a fájl címkéjéből vagy a jelbe rejtett szinkronszóból felismerve (a kibontást a DAC végzi).
ALTER TABLE tracks ADD COLUMN mqa boolean NOT NULL DEFAULT false;
-- Az eredeti (stúdió) mintavétel Hz-ben, ha a címke megadja.
ALTER TABLE tracks ADD COLUMN mqa_original_rate integer;
-- A verzió MQA, ha bármelyik száma az.
ALTER TABLE album_versions ADD COLUMN mqa boolean NOT NULL DEFAULT false;

-- Szókimondó tartalom (EXPLICIT), a címke szerint; a verzió az, ha bármelyik száma az.
ALTER TABLE tracks ADD COLUMN explicit boolean NOT NULL DEFAULT false;
ALTER TABLE album_versions ADD COLUMN explicit boolean NOT NULL DEFAULT false;

-- A következő szkennelés minden mappát újraolvas: közben megkeresi az MQA-fájlokat és az
-- EXPLICIT-jelölést.
UPDATE album_versions SET fingerprint = '';

-- Az album a legjobb verziója szerint MQA és EXPLICIT (mint a formátuma).
CREATE OR REPLACE VIEW album_overview AS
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
       (SELECT count(*) FROM album_versions c WHERE c.album_id = a.id) AS version_count,
       p.release_type,
       b.mqa,
       b.explicit
FROM albums a
JOIN LATERAL (SELECT * FROM album_versions v WHERE v.album_id = a.id ORDER BY v.id LIMIT 1) p ON true
JOIN LATERAL (SELECT * FROM album_versions v WHERE v.album_id = a.id
              ORDER BY quality_rank(v.quality) DESC, v.sample_rate DESC, v.bits DESC NULLS LAST, v.id
              LIMIT 1) b ON true
JOIN artists ar ON ar.id = p.artist_id;
