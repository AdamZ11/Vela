"""A tiszta számítások tesztjei (numpy kell hozzájuk, az Essentia nem)."""

import unittest

import numpy as np

from vela_analyzer import features
from vela_analyzer.audio import parse_ebur128
from vela_analyzer.worker import Config, free_slots, threads_from

RATE = 1000


def tone(seconds, level):
    t = np.arange(int(seconds * RATE)) / RATE
    return (level * np.sin(2 * np.pi * 50 * t)).astype(np.float32)


class Envelope(unittest.TestCase):
    def test_levels(self):
        env = features.envelope_db(np.concatenate([tone(1, 0.01), tone(1, 1.0)]), RATE)
        self.assertEqual(len(env), 4)
        self.assertAlmostEqual(float(env[0]), 20 * np.log10(0.01 / np.sqrt(2)), places=1)
        self.assertAlmostEqual(float(env[3]), 20 * np.log10(1 / np.sqrt(2)), places=1)

    def test_short(self):
        self.assertEqual(len(features.envelope_db(np.zeros(10, dtype=np.float32), RATE)), 0)


class IntroOutro(unittest.TestCase):
    def test_quiet_intro_and_outro(self):
        # 6 mp halk bevezető, 60 mp törzs, 10 mp lecsengés.
        x = np.concatenate([tone(6, 0.02), tone(60, 0.8), tone(10, 0.02)])
        intro, outro = features.intro_outro(features.envelope_db(x, RATE))
        self.assertEqual((intro, outro), (6000, 66000))

    def test_snaps_to_beats(self):
        x = np.concatenate([tone(6, 0.02), tone(60, 0.8), tone(10, 0.02)])
        intro, outro = features.intro_outro(features.envelope_db(x, RATE), beats=[5.6, 6.4, 65.8, 66.9])
        self.assertEqual((intro, outro), (5600, 65800))

    def test_steady_track(self):
        x = tone(30, 0.5)
        self.assertEqual(features.intro_outro(features.envelope_db(x, RATE)), (0, 30000))

    def test_silence_and_short(self):
        self.assertEqual(features.intro_outro(features.envelope_db(np.zeros(30 * RATE, dtype=np.float32), RATE)), (None, None))
        self.assertEqual(features.intro_outro(features.envelope_db(tone(2, 0.5), RATE)), (None, None))


class Summaries(unittest.TestCase):
    def test_deam_and_clip(self):
        self.assertEqual(features.deam_to_unit(1.0), 0.0)
        self.assertEqual(features.deam_to_unit(5.0), 0.5)
        self.assertEqual(features.deam_to_unit(12.0), 1.0)
        self.assertIsNone(features.clip01(float("nan")))

    def test_mean_rows(self):
        self.assertIsNone(features.mean_rows(np.zeros((0, 3))))
        np.testing.assert_allclose(features.mean_rows([[0.2, 0.8], [0.4, 0.6]]), [0.3, 0.7])

    def test_top_styles(self):
        labels = ["Jazz---Modal", "Electronic---House", "Rock---Indie Rock", "Pop---Ballad"]
        out = features.top_styles([0.1, 0.7, 0.02, 0.3], labels, k=3)
        self.assertEqual(out, [{"label": "Electronic---House", "score": 0.7}, {"label": "Pop---Ballad", "score": 0.3}, {"label": "Jazz---Modal", "score": 0.1}])

    def test_unit_vector(self):
        v = features.unit_vector([3.0, 4.0])
        self.assertEqual(v, [0.6, 0.8])
        self.assertIsNone(features.unit_vector([0.0, 0.0]))


EBUR128 = """
[Parsed_ebur128_0 @ 0x55d0] Summary:

  Integrated loudness:
    I:         -14.2 LUFS
    Threshold: -24.6 LUFS

  Loudness range:
    LRA:         6.5 LU
    Threshold: -34.6 LUFS
    LRA low:   -19.9 LUFS
    LRA high:  -13.4 LUFS

  True peak:
    Peak:       -1.1 dBFS
"""


class Loudness(unittest.TestCase):
    def test_parse(self):
        self.assertEqual(parse_ebur128("t: 0.1 M: -20 S: -21 I: -30.0 LUFS ...\n" + EBUR128), (-14.2, 6.5, -1.1))

    def test_silence(self):
        text = EBUR128.replace("-14.2 LUFS", "-70.0 LUFS").replace("-1.1 dBFS", "-inf dBFS")
        self.assertEqual(parse_ebur128(text), (None, 6.5, None))

    def test_missing(self):
        self.assertEqual(parse_ebur128("semmi"), (None, None, None))


class Settings(unittest.TestCase):
    def test_threads(self):
        self.assertEqual(threads_from(None, 8), 4)
        self.assertEqual(threads_from(None, 16), 8)
        self.assertEqual(threads_from(None, 64), 8)
        self.assertEqual(threads_from("", 2), 1)
        self.assertEqual(threads_from("6", 2), 6)
        self.assertEqual(threads_from("100", 2), 32)
        self.assertEqual(threads_from("x", 16), 8)

    def test_free_slots_follow_the_server_limit(self):
        self.assertEqual(free_slots(8, None, 3), 5)
        self.assertEqual(free_slots(8, 1, 0), 1, "lejátszás közben egyszerre egy")
        self.assertEqual(free_slots(8, 1, 3), 0, "a futók előbb végeznek")
        self.assertEqual(free_slots(2, 4, 0), 2)
        self.assertEqual(free_slots(4, None, 6), 0)

    def test_token_from_env_or_file(self):
        import os
        import tempfile

        self.assertEqual(Config({"VELA_ANALYZER_TOKEN": " abc "}).read_token(), "abc")
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "analyzer-token")
            cfg = Config({"VELA_ANALYZER_TOKEN_FILE": path})
            self.assertEqual(cfg.read_token(), "")
            with open(path, "w", encoding="utf-8") as f:
                f.write("vela_xyz\n")
            self.assertEqual(cfg.read_token(), "vela_xyz")


if __name__ == "__main__":
    unittest.main()
