"""A token generátor tesztjei. Futtatás: python -m unittest discover -s tools/tokens"""
import copy
import json
import re
import unittest
from pathlib import Path

import generate as g


def source() -> dict:
    return g.strip_comments(json.loads(g.SOURCE.read_text(encoding="utf-8")))


class ColorTests(unittest.TestCase):
    def test_parse_hex(self):
        self.assertEqual(g.parse_hex("#0A0A0C"), (10, 10, 12, 255))
        self.assertEqual(g.parse_hex("#FFFFFF0F"), (255, 255, 255, 15))
        for bad in ("0A0A0C", "#0A0A0", "#GGGGGG", "rgba(0,0,0,1)"):
            with self.assertRaises(g.TokenError):
                g.parse_hex(bad)

    def test_css_and_dart_color(self):
        self.assertEqual(g.css_color("#F4F4F5"), "#F4F4F5")
        self.assertEqual(g.css_color("#FFFFFF0F"), "rgba(255,255,255,0.06)")
        self.assertEqual(g.dart_color("#F0C46A"), "Color(0xFFF0C46A)")
        self.assertEqual(g.dart_color("#00000073"), "Color(0x73000000)")

    def test_contrast_matches_design_doc(self):
        # A design rendszer 3.4 táblázatának mért értékei (2 tizedesre kerekítve).
        cases = [
            ("#F4F4F5", "#0A0A0C", 18.00),
            ("#A1A1AA", "#111114", 7.35),
            ("#8A8A93", "#2A2A2F", 4.17),
            ("#F0C46A", "#111114", 11.50),
            ("#0A0A0C", "#FFFFFF", 19.78),
            ("#C7861A", "#FFFFFF", 3.06),
        ]
        for fg, bg, expected in cases:
            with self.subTest(fg=fg, bg=bg):
                self.assertAlmostEqual(g.contrast(fg, bg), expected, delta=0.02)


class NamingTests(unittest.TestCase):
    def test_kebab_and_camel(self):
        self.assertEqual(g.kebab("onPrimary"), "on-primary")
        self.assertEqual(g.kebab("waveformRemaining"), "waveform-remaining")
        self.assertEqual(g.camel("background", "base"), "backgroundBase")
        self.assertEqual(g.camel("1"), "s1")

    def test_fmt_num(self):
        self.assertEqual(g.fmt_num(1), "1")
        self.assertEqual(g.fmt_num(0.10), "0.1")
        self.assertEqual(g.fmt_num(-1.8), "-1.8")
        self.assertEqual(g.fmt_num(1.05), "1.05")


class ValidationTests(unittest.TestCase):
    def test_source_is_valid(self):
        g.validate(source())

    def test_missing_light_key_is_reported(self):
        tokens = source()
        del tokens["color"]["themes"]["light"]["player"]["playhead"]
        with self.assertRaisesRegex(g.TokenError, "light témából hiányzik: player.playhead"):
            g.validate(tokens)

    def test_bad_color_is_reported(self):
        tokens = source()
        tokens["color"]["themes"]["dark"]["text"]["primary"] = "fehér"
        with self.assertRaisesRegex(g.TokenError, "dark.text.primary"):
            g.validate(tokens)

    def test_low_contrast_is_reported(self):
        tokens = source()
        tokens["color"]["themes"]["dark"]["text"]["secondary"] = "#52525B"
        with self.assertRaisesRegex(g.TokenError, "Kontraszt túl kicsi \\(dark\\): text.secondary"):
            g.validate(tokens)

    def test_small_text_rule(self):
        tokens = source()
        tokens["typography"]["styles"]["meta"]["size"] = 11
        with self.assertRaisesRegex(g.TokenError, "meta: 12 px alatt"):
            g.validate(tokens)

    def test_unsorted_breakpoints(self):
        tokens = source()
        tokens["breakpoints"]["tablet"] = 2000
        with self.assertRaisesRegex(g.TokenError, "töréspontok"):
            g.validate(tokens)


class OutputTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tokens = g.load()
        cls.css = g.build_css(cls.tokens)
        cls.dart = g.build_dart(cls.tokens)

    def test_css_contains_core_variables(self):
        for needle in (
            "--vela-color-background-base: #0A0A0C;",
            "--vela-color-border-subtle: rgba(255,255,255,0.06);",
            "--vela-color-quality-hires-bg: rgba(240,196,106,0.1);",
            "--vela-text-h1-letter-spacing: -1px;",
            "--vela-text-h2-letter-spacing: -0.6px;",
            "--vela-easing-spring: cubic-bezier(0.3, 1.15, 0.6, 1);",
            "--vela-duration-base: 200ms;",
            '[data-theme="light"]',
            "@media (prefers-reduced-motion: reduce)",
            "font-variant-numeric: tabular-nums",
        ):
            with self.subTest(needle=needle):
                self.assertIn(needle, self.css)

    def test_css_braces_balanced_and_no_invalid_values(self):
        self.assertEqual(self.css.count("{"), self.css.count("}"))
        self.assertNotIn("táblázatos", self.css)  # a régi, érvénytelen features-numbers érték
        for line in self.css.splitlines():
            if line.strip().startswith("--vela-"):
                self.assertTrue(line.rstrip().endswith(";"), line)

    def test_reduced_motion_removes_movement(self):
        block = self.css.split("@media (prefers-reduced-motion: reduce)")[1]
        self.assertIn("--vela-distance-md: 0px;", block)
        self.assertIn("--vela-duration-slow: 0ms;", block)
        self.assertIn("--vela-duration-base: 120ms;", block)

    def test_dart_structure(self):
        self.assertIn("final class VelaColorScheme {", self.dart)
        self.assertIn("static const dark = VelaColorScheme(", self.dart)
        self.assertIn("static const light = VelaColorScheme(", self.dart)
        self.assertIn("backgroundBase: Color(0xFF0A0A0C),", self.dart)
        self.assertIn("static const Cubic standard = Cubic(0.2, 0.0, 0.0, 1.0);", self.dart)
        self.assertIn("static const Duration automixDefaultCrossfade = Duration(seconds: 8);", self.dart)
        self.assertIn("static const double s12 = 48.0;", self.dart)
        self.assertEqual(self.dart.count("{"), self.dart.count("}"))

    def test_every_dark_field_is_in_both_dart_themes(self):
        fields = re.findall(r"required this\.(\w+),", self.dart)
        self.assertGreater(len(fields), 30)
        for theme in ("dark", "light"):
            block = self.dart.split(f"static const {theme} = VelaColorScheme(")[1].split(");")[0]
            for f in fields:
                with self.subTest(theme=theme, field=f):
                    self.assertIn(f"    {f}: Color(", block)

    def test_generation_is_deterministic(self):
        again = g.load()
        self.assertEqual(g.build_css(again), self.css)
        self.assertEqual(g.build_dart(copy.deepcopy(again)), self.dart)


if __name__ == "__main__":
    unittest.main()
