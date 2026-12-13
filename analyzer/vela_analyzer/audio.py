"""Hang beolvasása ffmpeg-gel (minden formátum, DSD is), és a hangosság mérése (EBU R128)."""

import re
import subprocess

import numpy as np

# Ennél hosszabb számból csak az elejét elemzi (a hangosságot a teljes fájlból méri).
MAX_SECONDS = 20 * 60


class AudioError(Exception):
    """A fájl nem olvasható."""


def decode_mono(path, rate, max_seconds=MAX_SECONDS):
    """A fájl első hangsávja monóban, `rate` mintavétellel, float32-ként; és hogy csonka-e."""
    cmd = [
        "ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error",
        "-i", path, "-vn", "-map", "0:a:0", "-t", str(max_seconds),
        "-ac", "1", "-ar", str(rate), "-f", "f32le", "-",
    ]
    proc = subprocess.run(cmd, capture_output=True, check=False)
    if proc.returncode != 0:
        raise AudioError(_last_line(proc.stderr) or f"az ffmpeg {proc.returncode} kóddal kilépett")
    samples = np.frombuffer(proc.stdout, dtype=np.float32)
    if samples.size == 0:
        raise AudioError("nincs benne hang")
    partial = samples.size >= int(max_seconds * rate) - rate
    return samples, partial


def loudness(path):
    """Integrált hangosság (LUFS), hangosságtartomány (LU), valódi csúcs (dBTP) a teljes fájlból."""
    cmd = [
        "ffmpeg", "-nostdin", "-hide_banner", "-nostats", "-loglevel", "info",
        "-i", path, "-vn", "-map", "0:a:0", "-filter:a", "ebur128=peak=true:framelog=quiet", "-f", "null", "-",
    ]
    proc = subprocess.run(cmd, capture_output=True, check=False)
    if proc.returncode != 0:
        return None, None, None
    return parse_ebur128(proc.stderr.decode("utf-8", "replace"))


_NUM = r"(-?\d+(?:\.\d+)?|-inf|inf|nan)"


def parse_ebur128(text):
    """Az ffmpeg ebur128 szűrőjének összegzéséből: (I, LRA, csúcs); ami hiányzik, az `None`."""
    summary = text[text.rfind("Summary:"):] if "Summary:" in text else text

    def last(pattern):
        found = re.findall(pattern, summary)
        if not found:
            return None
        value = float(found[-1])
        return value if np.isfinite(value) else None

    integrated = last(r"I:\s+" + _NUM + r" LUFS")
    lra = last(r"LRA:\s+" + _NUM + r" LU\b")
    peak = last(r"Peak:\s+" + _NUM + r" dBFS")
    if integrated is not None and integrated <= -70.0:
        integrated = None
    return integrated, lra, peak


def _last_line(stderr):
    lines = [l.strip() for l in stderr.decode("utf-8", "replace").splitlines() if l.strip()]
    return lines[-1][:300] if lines else ""
