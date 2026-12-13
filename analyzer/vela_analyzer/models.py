"""A gépi tanulás modelljei (Essentia, MTG – UPF; CC BY-NC-SA 4.0).

Nincsenek a képfájlban: első induláskor tölti le őket a `/models` kötetbe, és ellenőrzi az
ellenőrzőösszegüket. Forrás: https://essentia.upf.edu/models/
"""

import hashlib
import json
import os
import shutil
import tempfile
import urllib.request

from . import USER_AGENT

BASE_URL = "https://essentia.upf.edu/models"

# fájl → (útvonal a BASE_URL alatt, SHA-256)
FILES = {
    "discogs-effnet-bs64-1.pb": ("feature-extractors/discogs-effnet", "3ed9af50d5367c0b9c795b294b00e7599e4943244f4cbd376869f3bfc87721b1"),
    "discogs_track_embeddings-effnet-bs64-1.pb": ("feature-extractors/discogs-effnet", "bc9af341852dfd8e84b75c4b2504e1b133ca145261149edc112d7d8f1594d355"),
    "msd-musicnn-1.pb": ("feature-extractors/musicnn", "cdea0722bcee7f731286843f2233e3aa69887bb5c3e2dce011eff55f38d04f3e"),
    "genre_discogs400-discogs-effnet-1.pb": ("classification-heads/genre_discogs400", "3885ba078a35249af94b8e5e4247689afac40deca4401a4bc888daf5a579c01c"),
    "genre_discogs400-discogs-effnet-1.json": ("classification-heads/genre_discogs400", "2d367319d9b782ffa10f69abf0e805b3ac4e10899025e5bdbaceda3919b243e0"),
    "mood_happy-discogs-effnet-1.pb": ("classification-heads/mood_happy", "de322aee7f4da29ecbd149c86e7964bd6fabe41ca85698a0be40a39d49e88633"),
    "mood_sad-discogs-effnet-1.pb": ("classification-heads/mood_sad", "4865cba49968b6ec295db3e8af6b4a7bb506b1a646628b9f07ee9910d52df82c"),
    "mood_relaxed-discogs-effnet-1.pb": ("classification-heads/mood_relaxed", "2c5aa6666b58fe80429a2dc677a135e9995922889b5a399af87d1c15f0ebb71d"),
    "mood_aggressive-discogs-effnet-1.pb": ("classification-heads/mood_aggressive", "7705284e3a67f23f04d3f2fd75e18a82c0e70db8875b7b6f7061f2432de80858"),
    "mood_party-discogs-effnet-1.pb": ("classification-heads/mood_party", "bbd773a27002978179dd6fc5ffb75b7c41e6a7e412b5c5254d51a025e5b9373e"),
    "danceability-discogs-effnet-1.pb": ("classification-heads/danceability", "e1251f02cdc846445e2bc1fb3fe9963e32728c5c000e009188ae47c8963cb4c4"),
    "deam-msd-musicnn-2.pb": ("classification-heads/deam", "beb5eeb0909266eeb78b8d6bb1323b10829cf2fe55e3c01a13fa1846fa98b371"),
}

# Hangulatfejek: a kimenet melyik oszlopa jelenti a hangulatot (a modellek leírása szerint,
# pl. mood_happy: ["happy", "non_happy"], mood_sad: ["non_sad", "sad"]).
MOODS = {
    "happy": ("mood_happy-discogs-effnet-1.pb", 0),
    "sad": ("mood_sad-discogs-effnet-1.pb", 1),
    "relaxed": ("mood_relaxed-discogs-effnet-1.pb", 1),
    "aggressive": ("mood_aggressive-discogs-effnet-1.pb", 0),
    "party": ("mood_party-discogs-effnet-1.pb", 1),
}
# danceability: ["danceable", "not_danceable"]
DANCEABILITY = ("danceability-discogs-effnet-1.pb", 0)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def ensure(directory, log=print, base_url=BASE_URL):
    """Letölti a hiányzó vagy sérült modelleket; kivételt dob, ha valamelyik nem sikerül."""
    os.makedirs(directory, exist_ok=True)
    for name, (folder, digest) in FILES.items():
        path = os.path.join(directory, name)
        if os.path.exists(path) and sha256(path) == digest:
            continue
        url = f"{base_url}/{folder}/{name}"
        log(f"modell letöltése: {name}")
        fd, tmp = tempfile.mkstemp(dir=directory, prefix=".letoltes-")
        try:
            req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
            with os.fdopen(fd, "wb") as out, urllib.request.urlopen(req, timeout=120) as res:
                shutil.copyfileobj(res, out, 1 << 20)
            got = sha256(tmp)
            if got != digest:
                raise RuntimeError(f"{name}: hibás ellenőrzőösszeg ({got})")
            os.replace(tmp, path)
        finally:
            if os.path.exists(tmp):
                os.remove(tmp)


class Models:
    """A betöltött modellek (folyamatonként egyszer)."""

    def __init__(self, directory):
        import essentia.standard as es

        def p(name):
            return os.path.join(directory, name)

        self.effnet = es.TensorflowPredictEffnetDiscogs(graphFilename=p("discogs-effnet-bs64-1.pb"), output="PartitionedCall:1")
        self.track = es.TensorflowPredictEffnetDiscogs(graphFilename=p("discogs_track_embeddings-effnet-bs64-1.pb"), output="PartitionedCall:0")
        self.genre = es.TensorflowPredict2D(
            graphFilename=p("genre_discogs400-discogs-effnet-1.pb"), input="serving_default_model_Placeholder", output="PartitionedCall:0"
        )
        self.moods = {name: (es.TensorflowPredict2D(graphFilename=p(f), output="model/Softmax"), i) for name, (f, i) in MOODS.items()}
        self.dance = (es.TensorflowPredict2D(graphFilename=p(DANCEABILITY[0]), output="model/Softmax"), DANCEABILITY[1])
        self.musicnn = es.TensorflowPredictMusiCNN(graphFilename=p("msd-musicnn-1.pb"), output="model/dense/BiasAdd")
        self.deam = es.TensorflowPredict2D(graphFilename=p("deam-msd-musicnn-2.pb"), output="model/Identity")
        with open(p("genre_discogs400-discogs-effnet-1.json"), encoding="utf-8") as f:
            self.labels = json.load(f)["classes"]
