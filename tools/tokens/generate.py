#!/usr/bin/env python3
"""Vela design token generátor.

Forrás:  design/tokens/vela.tokens.json
Kimenet: design/tokens/build/vela-tokens.css   (webes admin)
         packages/vela_ui/lib/src/vela_tokens.g.dart (Flutter appok, a vela_ui csomagban)

Használat:
    python tools/tokens/generate.py           # generálás
    python tools/tokens/generate.py --check   # csak ellenőrzés: érvényes-e a forrás,
                                              # és naprakészek-e a generált fájlok

Csak a Python standard könyvtárát használja.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SOURCE = REPO / "design" / "tokens" / "vela.tokens.json"
BUILD = REPO / "design" / "tokens" / "build"
CSS_OUT = BUILD / "vela-tokens.css"
DART_OUT = REPO / "packages" / "vela_ui" / "lib" / "src" / "vela_tokens.g.dart"

HEADER_NOTE = "GENERÁLT FÁJL – ne szerkeszd kézzel. Forrás: design/tokens/vela.tokens.json, generátor: tools/tokens/generate.py"

HEX_RE = re.compile(r"^#([0-9A-Fa-f]{6})([0-9A-Fa-f]{2})?$")


class TokenError(ValueError):
    """Érvénytelen token forrás."""


# --------------------------------------------------------------------------- #
# Segédfüggvények
# --------------------------------------------------------------------------- #

def strip_comments(node):
    """A "$comment" kulcsokat eltávolítja (dokumentációs célúak)."""
    if isinstance(node, dict):
        return {k: strip_comments(v) for k, v in node.items() if not k.startswith("$")}
    if isinstance(node, list):
        return [strip_comments(v) for v in node]
    return node


def parse_hex(value: str) -> tuple[int, int, int, int]:
    """'#RRGGBB' vagy '#RRGGBBAA' -> (r, g, b, a), 0–255."""
    m = HEX_RE.match(value)
    if not m:
        raise TokenError(f"Érvénytelen szín: {value!r} (elvárt: #RRGGBB vagy #RRGGBBAA)")
    rgb = m.group(1)
    alpha = m.group(2) or "FF"
    return (int(rgb[0:2], 16), int(rgb[2:4], 16), int(rgb[4:6], 16), int(alpha, 16))


def css_color(value: str) -> str:
    r, g, b, a = parse_hex(value)
    if a == 255:
        return f"#{r:02X}{g:02X}{b:02X}"
    return f"rgba({r},{g},{b},{fmt_num(round(a / 255, 2))})"


def dart_color(value: str) -> str:
    r, g, b, a = parse_hex(value)
    return f"Color(0x{a:02X}{r:02X}{g:02X}{b:02X})"


def fmt_num(n) -> str:
    """Számot rövid, stabil formában ír ki (1.0 -> 1, 0.10 -> 0.1)."""
    if isinstance(n, bool):
        raise TokenError(f"Szám helyett logikai érték: {n}")
    if isinstance(n, int):
        return str(n)
    text = f"{n:.4f}".rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


def kebab(name: str) -> str:
    """camelCase / számok -> kebab-case (backgroundBase -> background-base)."""
    s = re.sub(r"([a-z0-9])([A-Z])", r"\1-\2", name)
    return s.lower()


def camel(*parts: str) -> str:
    """Részekből lowerCamelCase azonosító ('background', 'base' -> backgroundBase)."""
    out = []
    for i, p in enumerate(parts):
        p = str(p)
        out.append(p if i == 0 else p[:1].upper() + p[1:])
    ident = "".join(out)
    if ident[:1].isdigit():
        ident = "s" + ident
    return ident


# --------------------------------------------------------------------------- #
# WCAG kontraszt
# --------------------------------------------------------------------------- #

def _linear(c: int) -> float:
    s = c / 255
    return s / 12.92 if s <= 0.04045 else ((s + 0.055) / 1.055) ** 2.4


def luminance(value: str) -> float:
    r, g, b, _ = parse_hex(value)
    return 0.2126 * _linear(r) + 0.7152 * _linear(g) + 0.0722 * _linear(b)


def contrast(fg: str, bg: str) -> float:
    l1, l2 = luminance(fg), luminance(bg)
    hi, lo = max(l1, l2), min(l1, l2)
    return (hi + 0.05) / (lo + 0.05)


# Kötelező kontrasztok (design rendszer 3.4). (téma, előtér útvonal, háttér útvonal, minimum)
CONTRAST_RULES = [
    # Sötét téma – szövegek
    ("dark", "text.primary", "background.elevated", 7.0),
    ("dark", "text.secondary", "background.elevated", 4.5),
    ("dark", "text.muted", "background.popover", 4.5),
    ("dark", "action.onPrimary", "action.primary", 7.0),
    ("dark", "action.accentText", "background.elevated", 4.5),
    ("dark", "status.successText", "background.elevated", 4.5),
    ("dark", "status.warning", "background.elevated", 4.5),
    ("dark", "status.danger", "background.elevated", 4.5),
    ("dark", "status.info", "background.elevated", 4.5),
    ("dark", "quality.hires", "background.card", 4.5),
    ("dark", "quality.dsd", "background.card", 4.5),
    ("dark", "quality.cd", "background.card", 4.5),
    # Világos téma – szövegek (a „kiemelt” felületre ott ikon + elsődleges szöveg kell)
    ("light", "text.primary", "background.elevated", 7.0),
    ("light", "text.secondary", "background.elevated", 4.5),
    ("light", "text.muted", "background.elevated", 4.5),
    ("light", "action.onPrimary", "action.primary", 7.0),
    ("light", "action.accentText", "background.card", 4.5),
    ("light", "status.danger", "background.card", 4.5),
    ("light", "status.info", "background.card", 4.5),
    ("light", "status.success", "background.card", 4.5),
    ("light", "status.warning", "background.card", 4.5),
    ("light", "quality.hires", "background.card", 4.5),
    ("light", "quality.dsd", "background.card", 4.5),
    # Grafika / UI elem: 3:1
    ("light", "action.accent", "background.card", 3.0),
]


def lookup(theme: dict, path: str) -> str:
    node = theme
    for key in path.split("."):
        node = node[key]
    return node


def check_contrast(themes: dict) -> list[str]:
    errors = []
    for theme_name, fg_path, bg_path, minimum in CONTRAST_RULES:
        theme = themes[theme_name]
        ratio = contrast(lookup(theme, fg_path), lookup(theme, bg_path))
        if ratio + 1e-9 < minimum:
            errors.append(
                f"Kontraszt túl kicsi ({theme_name}): {fg_path} a(z) {bg_path} felületen "
                f"{ratio:.2f}:1 < {minimum}:1"
            )
    return errors


# --------------------------------------------------------------------------- #
# Ellenőrzés
# --------------------------------------------------------------------------- #

def flatten(node: dict, prefix: tuple[str, ...] = ()) -> dict[tuple[str, ...], object]:
    out = {}
    for k, v in node.items():
        if isinstance(v, dict):
            out.update(flatten(v, prefix + (k,)))
        else:
            out[prefix + (k,)] = v
    return out


def validate(tokens: dict) -> None:
    errors: list[str] = []
    themes = tokens["color"]["themes"]
    if set(themes) != {"dark", "light"}:
        errors.append(f"A témák: dark és light kell legyen, van: {sorted(themes)}")
    else:
        dark_keys = set(flatten(themes["dark"]))
        light_keys = set(flatten(themes["light"]))
        for missing in sorted(dark_keys - light_keys):
            errors.append(f"A light témából hiányzik: {'.'.join(missing)}")
        for extra in sorted(light_keys - dark_keys):
            errors.append(f"A light témában felesleges kulcs: {'.'.join(extra)}")
        for name, theme in themes.items():
            for path, value in flatten(theme).items():
                try:
                    parse_hex(value)
                except (TokenError, TypeError):
                    errors.append(f"Érvénytelen szín: {name}.{'.'.join(path)} = {value!r}")

    for mood, pair in tokens["color"]["mood"].items():
        if len(pair) != 2:
            errors.append(f"A {mood} hangulatnak két színe kell legyen")
        for value in pair:
            try:
                parse_hex(value)
            except TokenError as e:
                errors.append(str(e))

    stops = tokens["color"]["spectrumStops"]
    if len(stops) != 4 or stops != sorted(stops) or stops[0] != 0 or stops[-1] != 1:
        errors.append("A spectrumStops 4 növekvő érték 0-tól 1-ig")

    families = tokens["typography"]["families"]
    for name, style in tokens["typography"]["styles"].items():
        if style["family"] not in families:
            errors.append(f"Ismeretlen betűcsalád a(z) {name} stílusban: {style['family']}")
        if style["weight"] not in (300, 400, 500, 600, 700):
            errors.append(f"Nem támogatott vastagság a(z) {name} stílusban: {style['weight']}")
        if style["size"] < 11:
            errors.append(f"11 px alatti betűméret: {name}")
        if style["size"] < tokens["typography"]["minReadableSize"] and not (
            style.get("uppercase") or style["family"] == "mono" or name == "caption"
        ):
            errors.append(f"{name}: 12 px alatt csak nagybetűs vagy monospace címke lehet")

    for name, curve in tokens["motion"]["easing"].items():
        if len(curve) != 4 or not (0 <= curve[0] <= 1 and 0 <= curve[2] <= 1):
            errors.append(f"Érvénytelen cubic-bezier: {name} = {curve}")

    bps = list(tokens["breakpoints"].values())
    if bps != sorted(bps):
        errors.append("A töréspontok nincsenek növekvő sorrendben")

    if not errors:
        errors.extend(check_contrast(themes))

    if errors:
        raise TokenError("A token forrás hibás:\n  - " + "\n  - ".join(errors))


# --------------------------------------------------------------------------- #
# CSS
# --------------------------------------------------------------------------- #

def css_theme_vars(theme: dict) -> list[str]:
    lines = []
    for path, value in flatten(theme).items():
        name = "--vela-color-" + "-".join(kebab(p) for p in path)
        lines.append(f"  {name}: {css_color(value)};")
    return lines


def css_tint_vars(theme: dict, tint: dict) -> list[str]:
    lines = []
    for group in ("status", "quality"):
        for key, value in theme[group].items():
            if key.endswith("Text"):
                continue
            r, g, b, _ = parse_hex(value)
            base = f"--vela-color-{group}-{kebab(key)}"
            lines.append(f"  {base}-bg: rgba({r},{g},{b},{fmt_num(tint['backgroundAlpha'])});")
            lines.append(f"  {base}-border: rgba({r},{g},{b},{fmt_num(tint['borderAlpha'])});")
    return lines


def css_font_stack(family: dict) -> str:
    names = [family["name"], *family["fallback"]]
    generic = {"system-ui", "sans-serif", "monospace", "ui-monospace", "serif"}
    return ", ".join(n if n in generic else f"'{n}'" for n in names)


def build_css(tokens: dict) -> str:
    color = tokens["color"]
    dark, light = color["themes"]["dark"], color["themes"]["light"]
    typo = tokens["typography"]
    motion = tokens["motion"]

    out = [f"/* {HEADER_NOTE} */", "", ":root {", "  color-scheme: dark;"]
    out += css_theme_vars(dark)
    out += css_tint_vars(dark, color["tint"])
    b = dark["brand"]
    stops = color["spectrumStops"]
    gradient = ", ".join(
        f"{css_color(b[k])} {fmt_num(s * 100)}%" for k, s in zip(("amber", "coral", "pink", "violet"), stops)
    )
    out.append(f"  --vela-gradient-spectrum: linear-gradient(90deg, {gradient});")
    for mood, (c1, c2) in color["mood"].items():
        out.append(f"  --vela-gradient-mood-{mood}: linear-gradient(135deg, {css_color(c1)}, {css_color(c2)});")

    out.append("")
    for name, fam in typo["families"].items():
        out.append(f"  --vela-font-{name}: {css_font_stack(fam)};")
    for name, s in typo["styles"].items():
        n = kebab(name)
        out.append(f"  --vela-text-{n}-size: {fmt_num(s['size'])}px;")
        out.append(f"  --vela-text-{n}-weight: {s['weight']};")
        out.append(f"  --vela-text-{n}-line-height: {fmt_num(s['lineHeight'])};")
        out.append(f"  --vela-text-{n}-letter-spacing: {fmt_num(s['letterSpacing'])}px;")

    out.append("")
    for group in ("radius", "space", "layout", "breakpoints"):
        for key, value in tokens[group].items():
            out.append(f"  --vela-{group}-{kebab(key)}: {fmt_num(value)}px;")
    for key, value in tokens["icon"].items():
        unit = "" if key == "strokeWidth" else "px"
        out.append(f"  --vela-icon-{kebab(key)}: {fmt_num(value)}{unit};")
    for key, e in tokens["elevation"].items():
        out.append(f"  --vela-shadow-{kebab(key)}: 0 {fmt_num(e['offsetY'])}px {fmt_num(e['blur'])}px {css_color(e['color'])};")

    out.append("")
    for key, ms in motion["duration"].items():
        out.append(f"  --vela-duration-{kebab(key)}: {ms}ms;")
    for key, ms in motion["special"].items():
        if key.endswith("Seconds"):
            continue
        out.append(f"  --vela-duration-{kebab(key)}: {ms}ms;")
    for key, c in motion["easing"].items():
        out.append(f"  --vela-easing-{kebab(key)}: cubic-bezier({', '.join(fmt_num(v) for v in c)});")
    for key, px in motion["distance"].items():
        out.append(f"  --vela-distance-{key}: {px}px;")
    out.append(f"  --vela-stagger-list: {motion['stagger']['list']}ms;")
    out.append(f"  --vela-stagger-grid: {motion['stagger']['grid']}ms;")
    out.append(f"  --vela-scale-press: {fmt_num(motion['scale']['press'])};")
    out.append("}")

    out += ["", "/* Világos téma (1.1-től): <html data-theme=\"light\"> */", '[data-theme="light"] {', "  color-scheme: light;"]
    out += css_theme_vars(light)
    out += css_tint_vars(light, color["tint"])
    lb = light["brand"]
    gradient_l = ", ".join(
        f"{css_color(lb[k])} {fmt_num(s * 100)}%" for k, s in zip(("amber", "coral", "pink", "violet"), stops)
    )
    out.append(f"  --vela-gradient-spectrum: linear-gradient(90deg, {gradient_l});")
    out.append("}")

    reduced = motion["reducedMotionMaxFade"]
    out += [
        "",
        "/* Csökkentett mozgás: minden elmozdulás 0, az áttűnések legfeljebb "
        f"{reduced} ms (design rendszer 6.1, funkcióspecifikáció 5.14). */",
        "@media (prefers-reduced-motion: reduce) {",
        "  :root {",
    ]
    for key, ms in motion["duration"].items():
        if key == "instant":
            continue
        out.append(f"    --vela-duration-{kebab(key)}: {min(ms, reduced) if key in ('fast', 'base') else 0}ms;")
    for key in motion["distance"]:
        out.append(f"    --vela-distance-{key}: 0px;")
    out.append("    --vela-scale-press: 1;")
    out += ["  }", "}"]

    out += ["", "/* Szövegstílusok */"]
    for name, s in typo["styles"].items():
        n = kebab(name)
        rules = [
            f"font-family: var(--vela-font-{s['family']})",
            f"font-size: var(--vela-text-{n}-size)",
            f"font-weight: var(--vela-text-{n}-weight)",
            f"line-height: var(--vela-text-{n}-line-height)",
            f"letter-spacing: var(--vela-text-{n}-letter-spacing)",
        ]
        if s.get("uppercase"):
            rules.append("text-transform: uppercase")
        if s.get("tabularNumbers"):
            rules.append("font-variant-numeric: tabular-nums")
        out.append(f".vela-text-{n} {{ " + "; ".join(rules) + "; }")
    out.append(".vela-tabular { font-variant-numeric: tabular-nums; }")

    return "\n".join(out) + "\n"


# --------------------------------------------------------------------------- #
# Dart (Flutter)
# --------------------------------------------------------------------------- #

def dart_double(n) -> str:
    text = fmt_num(n)
    return text if "." in text else text + ".0"


def build_dart(tokens: dict) -> str:
    color = tokens["color"]
    themes = color["themes"]
    typo = tokens["typography"]
    motion = tokens["motion"]

    fields = [(camel(*path), path) for path in flatten(themes["dark"])]

    out = [
        f"// {HEADER_NOTE}",
        "// ignore_for_file: public_member_api_docs",
        "",
        "import 'dart:ui' show Color, FontFeature, FontWeight, Offset;",
        "",
        "import 'package:flutter/animation.dart' show Cubic;",
        "import 'package:flutter/painting.dart' show BoxShadow, TextStyle;",
        "",
        "/// A Vela egy témájának színei. A sötét téma az 1.0 alapja, a világos 1.1-től.",
        "final class VelaColorScheme {",
        "  const VelaColorScheme({",
    ]
    out += [f"    required this.{f}," for f, _ in fields]
    out += ["  });", ""]
    out += [f"  final Color {f};" for f, _ in fields]
    out.append("")
    for theme_name in ("dark", "light"):
        theme = themes[theme_name]
        out.append(f"  static const {theme_name} = VelaColorScheme(")
        for f, path in fields:
            out.append(f"    {f}: {dart_color(lookup(theme, '.'.join(path)))},")
        out.append("  );")
        out.append("")
    b_keys = ("brandAmber", "brandCoral", "brandPink", "brandViolet")
    out.append("  /// A márkaspektrum színei a színátmenet sorrendjében.")
    out.append(f"  List<Color> get spectrum => [{', '.join(b_keys)}];")
    out.append("}")
    out.append("")

    tint = color["tint"]
    out += [
        "abstract final class VelaColorTokens {",
        f"  /// Állapot- és minőségcímke háttere: a szín ennyi átlátszatlansággal.",
        f"  static const double tintBackgroundAlpha = {dart_double(tint['backgroundAlpha'])};",
        f"  static const double tintBorderAlpha = {dart_double(tint['borderAlpha'])};",
        f"  static const List<double> spectrumStops = [{', '.join(dart_double(s) for s in color['spectrumStops'])}];",
    ]
    for mood, (c1, c2) in color["mood"].items():
        out.append(f"  static const List<Color> mood{mood[:1].upper() + mood[1:]} = [{dart_color(c1)}, {dart_color(c2)}];")
    cb = color["coverBackground"]
    out += [
        f"  static const double coverBackgroundMaxLightness = {dart_double(cb['maxLightness'])};",
        f"  static const double coverBackgroundMaxSaturation = {dart_double(cb['maxSaturation'])};",
        "}",
        "",
    ]

    weights = {300: "w300", 400: "w400", 500: "w500", 600: "w600", 700: "w700"}
    out += ["/// Betűcsaládok és szövegstílusok (szín nélkül: a színt a téma adja).", "abstract final class VelaTypography {"]
    for name, fam in typo["families"].items():
        out.append(f"  static const String {name}Family = '{fam['name']}';")
        fallback = ", ".join(f"'{f}'" for f in fam["fallback"])
        out.append(f"  static const List<String> {name}Fallback = [{fallback}];")
    out.append("")
    for name, s in typo["styles"].items():
        fam = s["family"]
        props = [
            f"fontFamily: {fam}Family",
            f"fontFamilyFallback: {fam}Fallback",
            f"fontSize: {dart_double(s['size'])}",
            f"fontWeight: FontWeight.{weights[s['weight']]}",
            f"height: {dart_double(s['lineHeight'])}",
            f"letterSpacing: {dart_double(s['letterSpacing'])}",
        ]
        if s.get("tabularNumbers"):
            props.append("fontFeatures: [FontFeature.tabularFigures()]")
        out.append(f"  static const TextStyle {name} = TextStyle({', '.join(props)});")
    if any(s.get("uppercase") for s in typo["styles"].values()):
        upper = [n for n, s in typo["styles"].items() if s.get("uppercase")]
        out.append(f"  /// Ezeket a stílusokat nagybetűsítve kell megjeleníteni: {', '.join(upper)}.")
        quoted = ", ".join(f"'{u}'" for u in upper)
        out.append(f"  static const Set<String> uppercaseStyles = {{{quoted}}};")
    out.append("  /// Táblázatos számjegyek – minden időnél, számlálónál, táblázatban.")
    out.append("  static const List<FontFeature> tabularFigures = [FontFeature.tabularFigures()];")
    for key, size in typo["mobileOverrides"].items():
        out.append(f"  static const double {key}SizeMobile = {dart_double(size)};")
    out.append(f"  static const double minReadableSize = {dart_double(typo['minReadableSize'])};")
    out.append("}")
    out.append("")

    def simple_class(class_name: str, doc: str, values: dict, prefix: str = "") -> list[str]:
        lines = [f"/// {doc}", f"abstract final class {class_name} {{"]
        for key, value in values.items():
            ident = camel(prefix, key) if prefix else camel(key)
            lines.append(f"  static const double {ident} = {dart_double(value)};")
        lines.append("}")
        lines.append("")
        return lines

    out += simple_class("VelaRadius", "Lekerekítések (px).", tokens["radius"])
    out += simple_class("VelaSpace", "Térközök a 4 px-es rácson (px).", tokens["space"], prefix="s")
    out += simple_class("VelaLayout", "Elrendezési méretek (px).", tokens["layout"])
    out += simple_class("VelaBreakpoints", "Töréspontok (logikai px, alsó határ).", tokens["breakpoints"])
    out += simple_class("VelaIcon", "Ikonméretek és vonalvastagság.", tokens["icon"])

    out += ["/// Árnyékok – csak lebegő elemeken.", "abstract final class VelaElevation {"]
    for key, e in tokens["elevation"].items():
        out.append(
            f"  static const List<BoxShadow> {key} = [BoxShadow(color: {dart_color(e['color'])}, "
            f"offset: Offset(0, {dart_double(e['offsetY'])}), blurRadius: {dart_double(e['blur'])})];"
        )
    out += ["}", ""]

    out += ["/// Mozgás: időtartamok, görbék, távolságok (design rendszer 6. fejezet).", "abstract final class VelaMotion {"]
    for key, ms in motion["duration"].items():
        out.append(f"  static const Duration {key} = Duration(milliseconds: {ms});")
    for key, ms in motion["special"].items():
        if key.endswith("Seconds"):
            out.append(f"  static const Duration {camel(key[: -len('Seconds')])} = Duration(seconds: {ms});")
        else:
            out.append(f"  static const Duration {key} = Duration(milliseconds: {ms});")
    for key, c in motion["easing"].items():
        out.append(f"  static const Cubic {key} = Cubic({', '.join(dart_double(v) for v in c)});")
    for key, px in motion["distance"].items():
        out.append(f"  static const double distance{key.upper()} = {dart_double(px)};")
    out.append(f"  static const Duration staggerList = Duration(milliseconds: {motion['stagger']['list']});")
    out.append(f"  static const Duration staggerGrid = Duration(milliseconds: {motion['stagger']['grid']});")
    out.append(f"  static const int staggerMaxItems = {motion['stagger']['maxItems']};")
    out.append(f"  static const double scalePress = {dart_double(motion['scale']['press'])};")
    out.append(f"  /// Csökkentett mozgásnál az áttűnések felső határa; elmozdulás nincs.")
    out.append(f"  static const Duration reducedMotionMaxFade = Duration(milliseconds: {motion['reducedMotionMaxFade']});")
    out += ["}", ""]

    return "\n".join(out)


# --------------------------------------------------------------------------- #
# Belépési pont
# --------------------------------------------------------------------------- #

def load(path: Path = SOURCE) -> dict:
    with path.open(encoding="utf-8") as f:
        tokens = strip_comments(json.load(f))
    validate(tokens)
    return tokens


def outputs(tokens: dict) -> dict[Path, str]:
    return {CSS_OUT: build_css(tokens), DART_OUT: build_dart(tokens)}


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")  # Windows konzolon is helyes ékezetek
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="csak ellenőrzés, nem ír fájlt")
    args = parser.parse_args(argv)

    try:
        tokens = load()
    except TokenError as e:
        print(e, file=sys.stderr)
        return 1

    stale = []
    for path, content in outputs(tokens).items():
        current = path.read_text(encoding="utf-8") if path.exists() else None
        if current == content:
            continue
        if args.check:
            stale.append(path)
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8", newline="\n")
            print(f"írva: {path.relative_to(REPO).as_posix()}")

    if stale:
        names = ", ".join(p.relative_to(REPO).as_posix() for p in stale)
        print(f"Elavult generált fájl(ok): {names}. Futtasd: python tools/tokens/generate.py", file=sys.stderr)
        return 1
    if args.check:
        print("A tokenek rendben vannak, a generált fájlok naprakészek.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
