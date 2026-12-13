-- A kiadás típusa: album, koncertalbum (live), EP vagy kislemez (single).
ALTER TABLE album_versions ADD COLUMN release_type text NOT NULL DEFAULT 'album'
    CHECK (release_type IN ('album', 'live', 'ep', 'single'));

-- A meglévő albumok első becslése a cím, a számok száma és hossza alapján (mint a szkennelésnél).
UPDATE album_versions v SET release_type = CASE
    WHEN lower(v.title) ~ '([-–]\s*single|\(single\)|\[single\])\s*$' THEN 'single'
    WHEN lower(v.title) ~ '([-–]\s*ep|\(ep\)|\[ep\]| ep)\s*$' THEN 'ep'
    WHEN v.duration_ms < 1800000 AND v.track_count <= 3
         AND (SELECT coalesce(max(t.duration_ms), 0) FROM tracks t WHERE t.version_id = v.id) < 600000 THEN 'single'
    WHEN v.duration_ms < 1800000 AND v.track_count <= 6 THEN 'ep'
    WHEN lower(v.title) ~ '(\(live|\[live|[-–] live|live (at|in|from) |unplugged|in concert|koncert| live$)' THEN 'live'
    ELSE 'album'
END;

-- A következő szkennelés minden mappát újraolvas, és a címkékből (RELEASETYPE) pontosítja.
UPDATE album_versions SET fingerprint = '';

-- Az album típusa az első verzióé (ahogy a címe és az előadója is).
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
       p.release_type
FROM albums a
JOIN LATERAL (SELECT * FROM album_versions v WHERE v.album_id = a.id ORDER BY v.id LIMIT 1) p ON true
JOIN LATERAL (SELECT * FROM album_versions v WHERE v.album_id = a.id
              ORDER BY quality_rank(v.quality) DESC, v.sample_rate DESC, v.bits DESC NULLS LAST, v.id
              LIMIT 1) b ON true
JOIN artists ar ON ar.id = p.artist_id;
