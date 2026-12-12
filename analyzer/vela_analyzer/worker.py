"""A fő ciklus: munkát kér a szervertől, párhuzamosan elemez, visszaküldi az eredményt.

Beállítások (környezeti változók):
  VELA_URL                  a szerver címe (alapból http://server:8080)
  VELA_ANALYZER_TOKEN       az elemző tokenje; ha nincs megadva, a VELA_ANALYZER_TOKEN_FILE
                            fájlból olvassa (alapból /data/analyzer-token, ezt a szerver írja)
  VELA_ANALYZER_THREADS     párhuzamosan elemzett számok (alapból a magok fele, legfeljebb 8)
  VELA_ANALYZER_NICE        a folyamat prioritása (alapból 10: a szerver és a lejátszás előnyt élvez)
  VELA_MODELS_DIR           a modellek helye (alapból /models)
  VELA_TMP_DIR              ide tölti le átmenetileg a hangfájlt
"""

import concurrent.futures as cf
import importlib.metadata
import os
import signal
import socket
import tempfile
import time
import urllib.error

from . import MODEL_VERSION, SIGNAL_VERSION, VERSION
from . import models as model_files
from .client import Client


def log(message):
    print(time.strftime("%Y-%m-%d %H:%M:%S"), message, flush=True)


def threads_from(value, cpus):
    """A párhuzamos elemzések száma: a megadott érték (1–32), különben a magok fele (1–8)."""
    try:
        n = int(value)
    except (TypeError, ValueError):
        n = 0
    if n > 0:
        return min(n, 32)
    return max(1, min(8, (cpus or 2) // 2))


class Config:
    def __init__(self, env=None):
        env = os.environ if env is None else env
        self.url = env.get("VELA_URL") or "http://server:8080"
        self.token = (env.get("VELA_ANALYZER_TOKEN") or "").strip()
        self.token_file = env.get("VELA_ANALYZER_TOKEN_FILE") or "/data/analyzer-token"
        self.models = env.get("VELA_MODELS_DIR") or "/models"
        self.tmp = env.get("VELA_TMP_DIR") or tempfile.gettempdir()
        self.threads = threads_from(env.get("VELA_ANALYZER_THREADS"), os.cpu_count())
        self.name = env.get("VELA_ANALYZER_NAME") or socket.gethostname()
        try:
            self.nice = int(env.get("VELA_ANALYZER_NICE") or 10)
        except ValueError:
            self.nice = 10

    def read_token(self):
        if self.token:
            return self.token
        try:
            with open(self.token_file, encoding="utf-8") as f:
                return f.read().strip()
        except OSError:
            return ""


WAIT_TEXT = {"paused": "vár: szüneteltetve", "night": "vár: csak éjszaka fut", "playback": "lassít: valaki zenét hallgat, egyszerre egy szám"}


def free_slots(threads, limit, running):
    """Hány új munkát kérhet most: a szerver korlátja (lejátszás közben 1) és a saját szálai szerint."""
    cap = threads if not limit else max(1, min(threads, int(limit)))
    return max(0, cap - running)

# Az elemző folyamatok saját állapota.
_STATE = {}


def _init(url, tmp, models_dir):
    import essentia

    essentia.log.infoActive = False
    essentia.log.warningActive = False
    _STATE.update(url=url, tmp=tmp, models_dir=models_dir, models=None)


def _job(job, token):
    from . import stages

    client = Client(_STATE["url"], token)
    track_id, stage = job["trackId"], job["stage"]
    started = time.monotonic()
    ext = os.path.splitext(job.get("fileName") or "")[1][:10]
    error = None
    with tempfile.TemporaryDirectory(dir=_STATE["tmp"], prefix="vela-") as d:
        path = os.path.join(d, "hang" + ext)
        try:
            client.download(track_id, path)
        except (urllib.error.URLError, OSError) as e:
            return f"#{track_id}: a fájl nem tölthető le ({e})"
        try:
            if stage == "signal":
                result = stages.analyze_signal(path)
            else:
                if _STATE["models"] is None:
                    _STATE["models"] = model_files.Models(_STATE["models_dir"])
                result = stages.analyze_model(path, _STATE["models"])
        except stages.AnalysisError as e:
            result, error = {}, str(e)[:300]
        except Exception as e:  # noqa: BLE001 – minden más hiba is az adott szám hibája
            result, error = {}, f"{type(e).__name__}: {e}"[:300]
    result.update(
        version=SIGNAL_VERSION if stage == "signal" else MODEL_VERSION,
        fileSize=job["fileSize"],
        modifiedAt=job["modifiedAt"],
        seconds=round(time.monotonic() - started, 2),
    )
    if error:
        result["error"] = error
    try:
        accepted = client.submit(track_id, stage, result)
    except (urllib.error.URLError, OSError) as e:
        return f"#{track_id} {stage}: az eredmény nem küldhető el ({e})"
    name = job.get("fileName") or ""
    status = f"hiba: {error}" if error else "kész"
    stale = "" if accepted else " – közben megváltozott, újra sorra kerül"
    return f"#{track_id} {stage} {name}: {status} ({result['seconds']} mp){stale}"


def main():
    cfg = Config()
    # A TensorFlow szálai: egy-egy elemzés egy magon fusson, a párhuzamosságot a folyamatok adják.
    for key in ("OMP_NUM_THREADS", "TF_NUM_INTRAOP_THREADS", "TF_NUM_INTEROP_THREADS"):
        os.environ.setdefault(key, "1")
    os.environ.setdefault("TF_CPP_MIN_LOG_LEVEL", "2")
    try:
        os.nice(cfg.nice)
    except OSError:
        pass
    # A konténer leállításakor azonnal kilép; a félbehagyott munkát a szerver 30 perc múlva újra kiosztja.
    signal.signal(signal.SIGTERM, lambda *_: os._exit(0))

    try:
        essentia_version = importlib.metadata.version("essentia-tensorflow")
    except importlib.metadata.PackageNotFoundError:
        essentia_version = "?"
    label = f"{VERSION} (Essentia {essentia_version})"
    log(f"Vela zeneelemző {label} · {cfg.threads} párhuzamos elemzés · szerver: {cfg.url}")

    while True:
        try:
            model_files.ensure(cfg.models, log)
            break
        except Exception as e:  # noqa: BLE001
            log(f"a modellek nem tölthetők le: {e}; újra 5 perc múlva")
            time.sleep(300)

    # Folyamatos adagolás: amint egy elemzés elkészül, jön a következő (nem várja meg a többit).
    backoff, last_wait, limit, next_claim = 5, None, None, 0.0
    running = set()
    with cf.ProcessPoolExecutor(max_workers=cfg.threads, initializer=_init, initargs=(cfg.url, cfg.tmp, cfg.models)) as pool:
        while True:
            free = free_slots(cfg.threads, limit, len(running))
            if free > 0 and time.monotonic() >= next_claim:
                token = cfg.read_token()
                if not token:
                    log(f"nincs elemzőtoken (VELA_ANALYZER_TOKEN vagy {cfg.token_file}); 30 mp múlva újra")
                    next_claim = time.monotonic() + 30
                    continue
                try:
                    res = Client(cfg.url, token).claim(cfg.name, (SIGNAL_VERSION, MODEL_VERSION), label, cfg.threads, free)
                    backoff = 5
                except urllib.error.HTTPError as e:
                    log(f"a szerver {e.code} hibát adott" + (" (rossz elemzőtoken?)" if e.code == 401 else ""))
                    next_claim = time.monotonic() + 60
                    continue
                except (urllib.error.URLError, OSError, ValueError) as e:
                    log(f"a szerver nem érhető el ({e}); {backoff} mp múlva újra")
                    next_claim = time.monotonic() + backoff
                    backoff = min(backoff * 2, 120)
                    continue

                jobs = res.get("jobs") or []
                limit = res.get("limit")
                wait = res.get("waiting")
                if wait != last_wait:
                    log(WAIT_TEXT.get(wait, f"vár: {wait}") if wait else "folytatja")
                    last_wait = wait
                for job in jobs[:free]:
                    running.add(pool.submit(_job, job, token))
                if len(jobs) < free:
                    # Nincs (több) munka, vagy várni kell: később kérdez újra.
                    next_claim = time.monotonic() + max(5, int(res.get("retryAfter") or 30))
                continue
            if running:
                timeout = None if free == 0 else max(0.5, next_claim - time.monotonic())
                done, running = cf.wait(running, timeout=timeout, return_when=cf.FIRST_COMPLETED)
                for f in done:
                    try:
                        log(f.result())
                    except Exception as e:  # noqa: BLE001 – egy elszállt folyamat ne állítsa le az elemzőt
                        log(f"az elemzés elszállt: {type(e).__name__}: {e}")
                if done:
                    # Felszabadult egy hely: rögtön kér a helyére újat.
                    next_claim = min(next_claim, time.monotonic())
            else:
                time.sleep(max(0.5, next_claim - time.monotonic()))
