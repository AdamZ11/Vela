-- Ajánló: a felhasználó visszajelzései a javasolt számokra.
--
-- skip: az automatikus folytatásból vagy a rádióból jött számot az első 30 másodpercben
--       átugrotta (enyhe negatív jel, 60 napig számít);
-- hide: „Ne javasold” (a szám többé nem kerül a javaslatok közé, amíg vissza nem vonja).
CREATE TABLE recommend_feedback (
    user_id   bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    track_id  bigint NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    kind      text NOT NULL CHECK (kind IN ('skip', 'hide')),
    at        timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX recommend_feedback_user ON recommend_feedback (user_id, track_id);
CREATE UNIQUE INDEX recommend_feedback_hide ON recommend_feedback (user_id, track_id) WHERE kind = 'hide';
