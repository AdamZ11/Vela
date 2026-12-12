"""A két elemzési szakasz egy letöltött fájlon."""

import math

from . import features
from .audio import AudioError, decode_mono, loudness


class AnalysisError(Exception):
    """A szám nem elemezhető (az ok a szervernek megy)."""


def _num(value, digits=4):
    value = float(value)
    return round(value, digits) if math.isfinite(value) else None


def analyze_signal(path):
    """Tempó, ütemek, hangnem, hangosság, intro és outro."""
    import essentia.standard as es

    try:
        samples, partial = decode_mono(path, 44100)
    except AudioError as e:
        raise AnalysisError(str(e)) from e
    if len(samples) < 44100 * 3:
        raise AnalysisError("túl rövid (3 mp alatt)")

    bpm, beats, confidence, _, _ = es.RhythmExtractor2013(method="multifeature")(samples)
    bpm = _num(bpm, 2)
    if bpm is not None and not 20.0 <= bpm <= 400.0:
        bpm = None
    beats = [round(float(b), 3) for b in beats if math.isfinite(b) and b >= 0][:50_000]
    key, scale, strength = es.KeyExtractor()(samples)
    integrated, lra, peak = loudness(path)
    intro, outro = features.intro_outro(features.envelope_db(samples, 44100), beats=beats)
    return {
        "bpm": bpm,
        "bpmConfidence": _num(confidence),
        "beats": beats if bpm is not None else [],
        "keyTonic": key or None,
        "keyScale": scale or None,
        "keyStrength": _num(strength),
        "loudnessLufs": _num(integrated, 2) if integrated is not None else None,
        "loudnessRange": _num(lra, 2) if lra is not None else None,
        "truePeakDb": _num(peak, 2) if peak is not None else None,
        "introEndMs": intro,
        "outroStartMs": outro,
        "partial": bool(partial),
    }


def analyze_model(path, models):
    """Energia, hangulat, táncolhatóság, műfaj és hasonlósági ujjlenyomat."""
    try:
        samples, _ = decode_mono(path, 16000)
    except AudioError as e:
        raise AnalysisError(str(e)) from e
    if len(samples) < 16000 * 3:
        raise AnalysisError("túl rövid (3 mp alatt)")

    emb = models.effnet(samples)
    if features.mean_rows(emb) is None:
        raise AnalysisError("túl rövid a gépi tanuláshoz")
    styles = features.top_styles(features.mean_rows(models.genre(emb)), models.labels)
    moods = {}
    for name, (head, index) in models.moods.items():
        value = features.clip01(features.mean_rows(head(emb))[index])
        if value is not None:
            moods[name] = round(value, 4)
    dance_head, dance_index = models.dance
    danceability = features.clip01(features.mean_rows(dance_head(emb))[dance_index])

    track = features.mean_rows(models.track(samples))
    embedding = features.unit_vector(track) if track is not None else None
    if embedding is None or len(embedding) != 512:
        raise AnalysisError("nem készült hasonlósági ujjlenyomat")

    va = features.mean_rows(models.deam(models.musicnn(samples)))
    valence = features.deam_to_unit(va[0]) if va is not None else None
    arousal = features.deam_to_unit(va[1]) if va is not None else None
    return {
        "energy": round(arousal, 4) if arousal is not None else None,
        "valence": round(valence, 4) if valence is not None else None,
        "danceability": round(danceability, 4) if danceability is not None else None,
        "moods": moods,
        "styles": styles,
        "embedding": embedding,
    }
