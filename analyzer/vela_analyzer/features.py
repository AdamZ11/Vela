"""Tiszta számítások (csak numpy): hangerő-burkoló, intro és outro, a modellek kimenetének
összegzése. Az Essentia nélkül is tesztelhető."""

import math

import numpy as np

# A burkoló egy lépése (másodperc).
HOP_SECONDS = 0.5
# Ennyi dB-lel a szám jellemző hangereje alatt még „szól” a zene.
DROP_DB = 8.0
# Ennyi lépésig (2 mp) kell a jellemző szinten maradnia, hogy ott kezdődjön a szám törzse.
HOLD = 4
# Ennyin belül a legközelebbi ütemhez igazít (másodperc).
SNAP_SECONDS = 1.0


def envelope_db(samples, rate, hop_seconds=HOP_SECONDS):
    """A jel RMS-szintje dB-ben, `hop_seconds` lépésekben."""
    hop = max(1, int(rate * hop_seconds))
    n = len(samples) // hop
    if n == 0:
        return np.zeros(0, dtype=np.float32)
    frames = np.asarray(samples[: n * hop], dtype=np.float32).reshape(n, hop)
    rms = np.sqrt(np.mean(np.square(frames, dtype=np.float64), axis=1) + 1e-12)
    return (20.0 * np.log10(rms)).astype(np.float32)


def _snap(seconds, beats):
    if not len(beats):
        return seconds
    beats = np.asarray(beats, dtype=np.float64)
    i = int(np.argmin(np.abs(beats - seconds)))
    return float(beats[i]) if abs(beats[i] - seconds) <= SNAP_SECONDS else seconds


def intro_outro(env, hop_seconds=HOP_SECONDS, beats=(), drop_db=DROP_DB, hold=HOLD):
    """Az intro vége és az outro kezdete (ezredmásodperc) a hangerő-burkolóból.

    Az intro vége az első pont, ahonnan a szint legalább `hold` lépésig a szám jellemző
    hangerejének (75. percentilis) közelében marad; az outro kezdete az utolsó ilyen szakasz
    vége. Mindkettőt a közeli ütemhez igazítja. Ha a szám végig egyenletes, az intro 0, az
    outro a szám vége. `(None, None)`, ha a szám ehhez túl rövid vagy csend.
    """
    env = np.asarray(env, dtype=np.float64)
    if len(env) < 2 * hold or not np.isfinite(env).all():
        return None, None
    ref = float(np.percentile(env, 75))
    if ref < -70.0:
        return None, None
    loud = env >= ref - drop_db
    windows = np.convolve(loud.astype(np.int32), np.ones(hold, dtype=np.int32), mode="valid") == hold
    idx = np.flatnonzero(windows)
    if not len(idx):
        return None, None
    first, last = int(idx[0]), int(idx[-1]) + hold
    duration = len(env) * hop_seconds
    intro = 0.0 if first == 0 else _snap(first * hop_seconds, beats)
    outro = duration if last >= len(env) else _snap(last * hop_seconds, beats)
    if outro <= intro:
        return int(round(intro * 1000)), None
    return int(round(intro * 1000)), int(round(outro * 1000))


def clip01(value):
    """0 és 1 közé szorítja; nem véges számra `None`."""
    value = float(value)
    if not math.isfinite(value):
        return None
    return min(1.0, max(0.0, value))


def deam_to_unit(value):
    """A DEAM-modell 1–9 skálájú értéke 0–1 között."""
    return clip01((float(value) - 1.0) / 8.0)


def mean_rows(predictions):
    """A modell soronkénti (darabonkénti) kimenetének átlaga; `None`, ha üres."""
    arr = np.asarray(predictions, dtype=np.float64)
    if arr.ndim != 2 or arr.shape[0] == 0:
        return None
    return arr.mean(axis=0)


def top_styles(mean_scores, labels, k=5, min_score=0.05):
    """A `k` legvalószínűbb stílus csökkenő sorrendben: `[{"label", "score"}]`."""
    scores = np.asarray(mean_scores, dtype=np.float64)
    order = np.argsort(-scores)[:k]
    out = []
    for i in order:
        score = clip01(scores[i])
        if score is not None and score >= min_score:
            out.append({"label": labels[int(i)], "score": round(score, 4)})
    return out


def unit_vector(vector):
    """L2-normált vektor listaként; `None`, ha nulla vagy nem véges."""
    v = np.asarray(vector, dtype=np.float64)
    norm = float(np.linalg.norm(v))
    if not math.isfinite(norm) or norm == 0.0:
        return None
    return [round(float(x), 6) for x in v / norm]
