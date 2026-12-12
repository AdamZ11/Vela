"""A Vela-szerver elemző-API-ja (csak a standard könyvtárral)."""

import json
import shutil
import urllib.error
import urllib.request

from . import USER_AGENT


class Client:
    def __init__(self, base_url, token, timeout=60):
        self.base = base_url.rstrip("/")
        self.token = token
        self.timeout = timeout

    def _open(self, method, path, body=None):
        data = None if body is None else json.dumps(body, allow_nan=False).encode("utf-8")
        req = urllib.request.Request(self.base + path, data=data, method=method)
        req.add_header("Authorization", f"Bearer {self.token}")
        req.add_header("User-Agent", USER_AGENT)
        if data is not None:
            req.add_header("Content-Type", "application/json")
        return urllib.request.urlopen(req, timeout=self.timeout)

    def claim(self, worker, versions, label, threads, max_jobs):
        body = {"worker": worker, "version": {"signal": versions[0], "model": versions[1], "label": label}, "threads": threads, "max": max_jobs}
        with self._open("POST", "/api/analyzer/claim", body) as res:
            return json.load(res)

    def download(self, track_id, dest):
        with self._open("GET", f"/api/analyzer/tracks/{track_id}/file") as res, open(dest, "wb") as out:
            shutil.copyfileobj(res, out, 1 << 20)

    def submit(self, track_id, stage, result):
        """Igaz, ha a szerver elfogadta; hamis, ha az eredmény elavult (a fájl közben változott)."""
        try:
            with self._open("PUT", f"/api/analyzer/tracks/{track_id}/{stage}", result):
                return True
        except urllib.error.HTTPError as e:
            if e.code in (404, 409):
                return False
            raise
