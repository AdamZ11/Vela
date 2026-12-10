"""Vela márkacsomag generátor: SVG forrásokból minden platformra PNG/ICO."""
import os, subprocess, sys, json, shutil

ROOT = sys.argv[1]
if os.path.exists(ROOT):
    shutil.rmtree(ROOT)

BG = "#0A0A0C"
WHITE = "#F4F4F5"
INK = "#0A0A0C"
SPEC_D = ["#F0C46A", "#F5906B", "#EC6F9B", "#A78BFA"]
SPEC_L = ["#C7861A", "#E0663D", "#D04479", "#7353DB"]
GRAY = ["#E4E4E7", "#CACACF", "#AFAFB6", "#94949C"]
BARS = [(35.75, 17.2, 32.6), (41.25, 15.1, 23.2), (46.75, 13.1, 13.7), (52.25, 11.0, 4.3)]
SAIL = "M8.75 10 L29.75 54 L29.75 18 Z"


def d(*p):
    path = os.path.join(ROOT, *p)
    os.makedirs(path, exist_ok=True)
    return path


def mark(sail, bars, cls=False):
    s = f'<path d="{SAIL}" fill="{sail}" stroke="{sail}" stroke-width="2" stroke-linejoin="round"{" class=\"sail\"" if cls else ""}/>'
    for i, (x, y, h) in enumerate(BARS):
        c = bars[i] if isinstance(bars, list) else bars
        s += f'<rect x="{x}" y="{y}" width="4" height="{h}" rx="2" fill="{c}"{f" class=\"bar b{i+1}\"" if cls else ""}/>'
    return s


def glyph(color):
    """Egyszerűsített 32-es rácsú jel kis méretekhez (favicon, tálca, értesítés)."""
    return (f'<path d="M6 7 L15 25 L15 10 Z" fill="{color}" stroke="{color}" stroke-width="1.2" stroke-linejoin="round"/>'
            f'<rect x="17.5" y="9.8" width="2.6" height="12.4" rx="1.3" fill="{color}"/>'
            f'<rect x="21.3" y="8.6" width="2.6" height="7.6" rx="1.3" fill="{color}"/>'
            f'<rect x="25.1" y="7.4" width="2.6" height="3.2" rx="1.3" fill="{color}"/>')


def glyph_color():
    return (f'<path d="M6 7 L15 25 L15 10 Z" fill="{WHITE}" stroke="{WHITE}" stroke-width="1.2" stroke-linejoin="round"/>'
            '<rect x="17.5" y="9.8" width="2.6" height="12.4" rx="1.3" fill="#F0C46A"/>'
            '<rect x="21.3" y="8.6" width="2.6" height="7.6" rx="1.3" fill="#EC6F9B"/>'
            '<rect x="25.1" y="7.4" width="2.6" height="3.2" rx="1.3" fill="#A78BFA"/>')


def word(color, cls=""):
    c = f' class="{cls}"' if cls else ""
    return (f'<g{c} fill="none" stroke="{color}" stroke-width="5.5" stroke-linecap="round" stroke-linejoin="round">'
            '<path d="M3 12 L14 40 L25 12"/><path d="M35.5 26 H62.5 A13.5 13.5 0 1 0 58.5 35.5"/>'
            '<path d="M74.5 3 V40"/><path d="M86.5 26 A13.5 13.5 0 1 0 113.5 26 A13.5 13.5 0 1 0 86.5 26"/>'
            '<path d="M113.5 12.5 V40"/></g>')


def admin_word(color):
    return (f'<g fill="none" stroke="{color}" stroke-width="5.5" stroke-linecap="round" stroke-linejoin="round">'
            '<path d="M3 26 A13.5 13.5 0 1 0 30 26 A13.5 13.5 0 1 0 3 26"/><path d="M30 12.5 V40"/>'
            '<path d="M38.5 26 A13.5 13.5 0 1 0 65.5 26 A13.5 13.5 0 1 0 38.5 26"/><path d="M65.5 3 V40"/>'
            '<path d="M76 12.5 V40"/><path d="M76 22 A9 9 0 0 1 94 22 V40"/><path d="M94 22 A9 9 0 0 1 112 22 V40"/>'
            '<path d="M123 12.5 V40"/>'
            '<path d="M134 12.5 V40"/><path d="M134 24 A11 11 0 0 1 156 24 V40"/></g>'
            f'<circle cx="123" cy="3.2" r="3.2" fill="{color}"/>')


def svg(vb, body, title):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}" role="img" aria-label="{title}">'
            f'<title>{title}</title>{body}</svg>\n')


def save(folder, name, content):
    p = os.path.join(d(folder), name)
    with open(p, "w", encoding="utf-8") as f:
        f.write(content)
    return p


def png(src, out, w, h=None, bg=None, noalpha=False):
    os.makedirs(os.path.dirname(out), exist_ok=True)
    cmd = ["rsvg-convert", "-w", str(w)]
    if h:
        cmd += ["-h", str(h)]
    if bg:
        cmd += ["-b", bg]
    cmd += [src, "-o", out]
    subprocess.run(cmd, check=True)
    if noalpha:
        subprocess.run(["convert", out, "-background", BG, "-alpha", "remove", "-alpha", "off", out], check=True)


def ico(pngs, out):
    subprocess.run(["convert", *pngs, out], check=True)


def plate(w, h, inner, inner_w, inner_h, frac, bg=BG, rx=0):
    """Tömör háttérlap, közepén arányosan méretezett tartalom."""
    s = min(w * frac / inner_w, h * frac / inner_h)
    tx = (w - inner_w * s) / 2
    ty = (h - inner_h * s) / 2
    r = f' rx="{rx}"' if rx else ""
    bgr = f'<rect width="{w}" height="{h}"{r} fill="{bg}"/>' if bg else ""
    return bgr + f'<g transform="translate({tx:.2f} {ty:.2f}) scale({s:.4f})">{inner}</g>'


# ---------------------------------------------------------------- 01 logó
L = "01-logo/svg"
LP = os.path.join(ROOT, "01-logo/png")

def horiz(sail, spec, wc):
    return mark(sail, spec) + f'<g transform="translate(76 14.4) scale(0.82)">{word(wc)}</g>'

def stacked(sail, spec, wc):
    return f'<g transform="translate(28 0)">{mark(sail, spec)}</g><g transform="translate(19.2 66) scale(0.7)">{word(wc)}</g>'

def admin_lock(sail, spec, wc, ac, line):
    return (horiz(sail, spec, wc) + f'<path d="M186 20 V48" stroke="{line}" stroke-width="1.5" stroke-linecap="round"/>'
            f'<g transform="translate(198 25.2) scale(0.55)">{admin_word(ac)}</g>')

logos = {
    "vela-mark-dark.svg": ("0 0 64 64", mark(WHITE, SPEC_D), "Vela logójel, sötét alapra"),
    "vela-mark-light.svg": ("0 0 64 64", mark(INK, SPEC_L), "Vela logójel, világos alapra"),
    "vela-mark-mono-white.svg": ("0 0 64 64", mark("#FFFFFF", "#FFFFFF"), "Vela logójel, fehér"),
    "vela-mark-mono-black.svg": ("0 0 64 64", mark("#000000", "#000000"), "Vela logójel, fekete"),
    "vela-mark-grayscale.svg": ("0 0 64 64", mark("#FFFFFF", GRAY), "Vela logójel, szürkeárnyalatos"),
    "vela-glyph-white.svg": ("0 0 32 32", glyph("#FFFFFF"), "Vela kis jel, fehér"),
    "vela-glyph-black.svg": ("0 0 32 32", glyph("#000000"), "Vela kis jel, fekete"),
    "vela-wordmark-dark.svg": ("0 0 119 44", word(WHITE), "Vela betűkép, sötét alapra"),
    "vela-wordmark-light.svg": ("0 0 119 44", word(INK), "Vela betűkép, világos alapra"),
    "vela-lockup-horizontal-dark.svg": ("0 0 177 64", horiz(WHITE, SPEC_D, WHITE), "Vela logó vízszintes, sötét alapra"),
    "vela-lockup-horizontal-light.svg": ("0 0 177 64", horiz(INK, SPEC_L, INK), "Vela logó vízszintes, világos alapra"),
    "vela-lockup-horizontal-mono-white.svg": ("0 0 177 64", horiz("#FFFFFF", "#FFFFFF", "#FFFFFF"), "Vela logó vízszintes, fehér"),
    "vela-lockup-horizontal-mono-black.svg": ("0 0 177 64", horiz("#000000", "#000000", "#000000"), "Vela logó vízszintes, fekete"),
    "vela-lockup-stacked-dark.svg": ("0 0 120 100", stacked(WHITE, SPEC_D, WHITE), "Vela logó álló, sötét alapra"),
    "vela-lockup-stacked-light.svg": ("0 0 120 100", stacked(INK, SPEC_L, INK), "Vela logó álló, világos alapra"),
    "vela-admin-lockup-dark.svg": ("0 0 292 64", admin_lock(WHITE, SPEC_D, WHITE, "#A1A1AA", "#3F3F46"), "Vela admin logó, sötét alapra"),
    "vela-admin-lockup-light.svg": ("0 0 292 64", admin_lock(INK, SPEC_L, INK, "#52525B", "#D4D4D8"), "Vela admin logó, világos alapra"),
}
for name, (vb, body, title) in logos.items():
    p = save(L, name, svg(vb, body, title))
    base = name[:-4]
    w = {"0 0 64 64": 512, "0 0 32 32": 256, "0 0 119 44": 952, "0 0 177 64": 1416, "0 0 120 100": 960, "0 0 292 64": 1752}[vb]
    png(p, os.path.join(LP, f"{base}.png"), w)

# ---------------------------------------------------------------- forrás ikonok
SRC = "02-ikonok/forras-svg"
app_rounded = save(SRC, "vela-app-icon-rounded.svg", svg("0 0 1024 1024",
    '<defs><linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#17171B"/><stop offset="1" stop-color="#0A0A0C"/></linearGradient></defs>'
    '<rect width="1024" height="1024" rx="228" fill="url(#bg)"/>'
    '<rect x="2" y="2" width="1020" height="1020" rx="226" fill="none" stroke="#FFFFFF" stroke-opacity="0.07" stroke-width="4"/>'
    f'<g transform="translate(192 192) scale(10)">{mark(WHITE, SPEC_D)}</g>', "Vela appikon, lekerekített"))
app_square = save(SRC, "vela-app-icon-square.svg", svg("0 0 1024 1024",
    '<defs><linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#17171B"/><stop offset="1" stop-color="#0A0A0C"/></linearGradient></defs>'
    '<rect width="1024" height="1024" fill="url(#bg)"/>'
    f'<g transform="translate(192 192) scale(10)">{mark(WHITE, SPEC_D)}</g>', "Vela appikon, négyzetes"))
app_round = save(SRC, "vela-app-icon-round.svg", svg("0 0 1024 1024",
    f'<circle cx="512" cy="512" r="512" fill="{BG}"/><g transform="translate(212 212) scale(9.375)">{mark(WHITE, SPEC_D)}</g>', "Vela appikon, kerek"))
fav = save(SRC, "vela-favicon.svg", svg("0 0 32 32", f'<rect width="32" height="32" rx="7" fill="{BG}"/>' + glyph_color(), "Vela favicon"))
fg = save(SRC, "android-adaptive-foreground.svg", svg("0 0 432 432",
    f'<g transform="translate(91 91) scale(3.92)">{mark(WHITE, SPEC_D)}</g>', "Vela Android adaptív előtér"))
mono = save(SRC, "android-adaptive-monochrome.svg", svg("0 0 432 432",
    f'<g transform="translate(91 91) scale(3.92)">{mark("#FFFFFF", "#FFFFFF")}</g>', "Vela Android monokróm ikon"))
splash_icon = save(SRC, "android-splash-icon.svg", svg("0 0 1152 1152",
    f'<g transform="translate(256 256) scale(10)">{mark(WHITE, SPEC_D)}</g>', "Vela Android 12+ splash ikon"))
ios_dark = save(SRC, "ios-app-icon-dark.svg", svg("0 0 1024 1024",
    f'<g transform="translate(192 192) scale(10)">{mark(WHITE, SPEC_D)}</g>', "Vela iOS sötét ikon"))
ios_tint = save(SRC, "ios-app-icon-tinted.svg", svg("0 0 1024 1024",
    f'<g transform="translate(192 192) scale(10)">{mark("#FFFFFF", GRAY)}</g>', "Vela iOS színezhető ikon"))
notif = save(SRC, "android-notification.svg", svg("0 0 32 32", glyph("#FFFFFF"), "Vela értesítési ikon"))
tray_w = save(SRC, "windows-tray-white.svg", svg("0 0 32 32", glyph("#FFFFFF"), "Vela tálcaikon, fehér"))
tray_b = save(SRC, "windows-tray-black.svg", svg("0 0 32 32", glyph("#000000"), "Vela tálcaikon, fekete"))

H = os.path.join(ROOT, "01-logo/svg/vela-lockup-horizontal-dark.svg")
S = os.path.join(ROOT, "01-logo/svg/vela-lockup-stacked-dark.svg")

# ---------------------------------------------------------------- Windows
W = os.path.join(ROOT, "02-ikonok/windows")
tmp = os.path.join(ROOT, "_tmp"); os.makedirs(tmp, exist_ok=True)
icos = []
for s in (16, 20, 24, 32):
    o = os.path.join(tmp, f"i{s}.png"); png(fav, o, s); icos.append(o)
for s in (40, 48, 64, 96, 128, 256):
    o = os.path.join(tmp, f"i{s}.png"); png(app_rounded, o, s); icos.append(o)
os.makedirs(W, exist_ok=True)
ico(icos, os.path.join(W, "vela.ico"))
for s in (16, 32, 48, 256):
    shutil.copy(os.path.join(tmp, f"i{s}.png"), os.path.join(W, f"vela-{s}.png"))
for col, src in (("white", tray_w), ("black", tray_b)):
    ps = []
    for s in (16, 20, 24, 32):
        o = os.path.join(W, "tray", f"vela-tray-{col}-{s}.png"); png(src, o, s); ps.append(o)
    ico(ps, os.path.join(W, "tray", f"vela-tray-{col}.ico"))

M = os.path.join(W, "msix-assets")
mk = mark(WHITE, SPEC_D)
hz = horiz(WHITE, SPEC_D, WHITE)
st = stacked(WHITE, SPEC_D, WHITE)
def tile(name, w, h, inner, iw, ih, frac, bg=BG):
    p = os.path.join(tmp, name + ".svg")
    with open(p, "w") as f:
        f.write(svg(f"0 0 {w} {h}", plate(w, h, inner, iw, ih, frac, bg), name))
    png(p, os.path.join(M, name + ".png"), w, h)
for sc, f in ((100, 1), (200, 2), (400, 4)):
    tile(f"Square44x44Logo.scale-{sc}", 44 * f, 44 * f, mk, 64, 64, 0.9)
    tile(f"Square150x150Logo.scale-{sc}", 150 * f, 150 * f, mk, 64, 64, 0.6)
    tile(f"SmallTile.scale-{sc}", 71 * f, 71 * f, mk, 64, 64, 0.7)
for sc, f in ((100, 1), (200, 2)):
    tile(f"Wide310x150Logo.scale-{sc}", 310 * f, 150 * f, hz, 177, 64, 0.62)
    tile(f"LargeTile.scale-{sc}", 310 * f, 310 * f, st, 120, 100, 0.55)
    tile(f"SplashScreen.scale-{sc}", 620 * f, 300 * f, hz, 177, 64, 0.5, bg=None)
    png(app_rounded, os.path.join(M, f"StoreLogo.scale-{sc}.png"), 50 * f)
for s in (16, 24, 32, 48, 256):
    src = fav if s <= 32 else app_rounded
    png(src, os.path.join(M, f"Square44x44Logo.targetsize-{s}.png"), s)

# ---------------------------------------------------------------- Android
A = os.path.join(ROOT, "02-ikonok/android/res")
dens = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}
for dn, f in dens.items():
    png(app_rounded, os.path.join(A, f"mipmap-{dn}", "ic_launcher.png"), int(48 * f))
    png(app_round, os.path.join(A, f"mipmap-{dn}", "ic_launcher_round.png"), int(48 * f))
    png(fg, os.path.join(A, f"mipmap-{dn}", "ic_launcher_foreground.png"), int(108 * f))
    png(mono, os.path.join(A, f"mipmap-{dn}", "ic_launcher_monochrome.png"), int(108 * f))
    png(notif, os.path.join(A, f"drawable-{dn}", "ic_stat_vela.png"), int(24 * f))
    png(splash_icon, os.path.join(A, f"drawable-{dn}", "splash_icon.png"), int(288 * f))
os.makedirs(os.path.join(A, "mipmap-anydpi-v26"), exist_ok=True)
for n in ("ic_launcher.xml", "ic_launcher_round.xml"):
    with open(os.path.join(A, "mipmap-anydpi-v26", n), "w") as f:
        f.write('<?xml version="1.0" encoding="utf-8"?>\n<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
                '    <background android:drawable="@color/ic_launcher_background"/>\n'
                '    <foreground android:drawable="@mipmap/ic_launcher_foreground"/>\n'
                '    <monochrome android:drawable="@mipmap/ic_launcher_monochrome"/>\n</adaptive-icon>\n')
os.makedirs(os.path.join(A, "values"), exist_ok=True)
with open(os.path.join(A, "values", "vela_colors.xml"), "w") as f:
    f.write('<?xml version="1.0" encoding="utf-8"?>\n<resources>\n    <color name="ic_launcher_background">#0A0A0C</color>\n'
            '    <color name="vela_background">#0A0A0C</color>\n    <color name="vela_white">#F4F4F5</color>\n'
            '    <color name="vela_amber">#F0C46A</color>\n    <color name="vela_coral">#F5906B</color>\n'
            '    <color name="vela_pink">#EC6F9B</color>\n    <color name="vela_violet">#A78BFA</color>\n</resources>\n')
png(app_square, os.path.join(ROOT, "02-ikonok/android/play-store-icon-512.png"), 512, noalpha=True)

# ---------------------------------------------------------------- iOS
I = os.path.join(ROOT, "02-ikonok/ios")
png(app_square, os.path.join(I, "AppIcon-1024.png"), 1024, noalpha=True)
png(ios_dark, os.path.join(I, "AppIcon-1024-dark.png"), 1024)
png(ios_tint, os.path.join(I, "AppIcon-1024-tinted.png"), 1024)
for sc in (1, 2, 3):
    png(S, os.path.join(I, "launch-screen", f"vela-launch-logo@{sc}x.png" if sc > 1 else "vela-launch-logo.png"), 144 * sc)
with open(os.path.join(I, "Contents.json"), "w") as f:
    json.dump({"images": [
        {"filename": "AppIcon-1024.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"},
        {"appearances": [{"appearance": "luminosity", "value": "dark"}], "filename": "AppIcon-1024-dark.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"},
        {"appearances": [{"appearance": "luminosity", "value": "tinted"}], "filename": "AppIcon-1024-tinted.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}],
        "info": {"author": "xcode", "version": 1}}, f, indent=2)

# ---------------------------------------------------------------- web admin
WA = os.path.join(ROOT, "02-ikonok/web-admin")
os.makedirs(WA, exist_ok=True)
fp = []
for s in (16, 32, 48):
    o = os.path.join(tmp, f"f{s}.png"); png(fav, o, s); fp.append(o)
ico(fp, os.path.join(WA, "favicon.ico"))
shutil.copy(fav, os.path.join(WA, "favicon.svg"))
png(app_square, os.path.join(WA, "apple-touch-icon.png"), 180, noalpha=True)
png(app_rounded, os.path.join(WA, "icon-192.png"), 192)
png(app_rounded, os.path.join(WA, "icon-512.png"), 512)
mask = os.path.join(tmp, "mask.svg")
with open(mask, "w") as f:
    f.write(svg("0 0 512 512", plate(512, 512, mk, 64, 64, 0.56), "maskable"))
png(mask, os.path.join(WA, "icon-maskable-512.png"), 512)
shutil.copy(os.path.join(ROOT, "01-logo/svg/vela-admin-lockup-dark.svg"), os.path.join(WA, "vela-admin-logo.svg"))
with open(os.path.join(WA, "site.webmanifest"), "w", encoding="utf-8") as f:
    json.dump({"name": "Vela Admin", "short_name": "Vela Admin", "start_url": "/", "display": "standalone",
               "background_color": "#0A0A0C", "theme_color": "#0A0A0C",
               "icons": [{"src": "/icon-192.png", "sizes": "192x192", "type": "image/png"},
                         {"src": "/icon-512.png", "sizes": "512x512", "type": "image/png"},
                         {"src": "/icon-maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable"}]},
              f, ensure_ascii=False, indent=2)

# ---------------------------------------------------------------- 03 splash
SP = d("03-splash")
splash_css = ('<style>'
    '.sail{transform-box:fill-box;transform-origin:50% 100%;animation:v-sail .7s cubic-bezier(.2,.9,.3,1) .1s both}'
    '.bar{transform-box:fill-box;transform-origin:50% 0;animation:v-in .45s cubic-bezier(.3,1.5,.5,1) both,v-lv 1.2s ease-in-out infinite}'
    '.b1{animation-delay:.55s,1.9s}.b2{animation-delay:.68s,2.2s}.b3{animation-delay:.81s,2.5s}.b4{animation-delay:.94s,2.8s}'
    '.word{animation:v-word .6s ease-out 1.15s both}'
    '@keyframes v-sail{from{opacity:0;transform:translateY(10px) scale(.9)}to{opacity:1;transform:none}}'
    '@keyframes v-in{from{transform:scaleY(0)}to{transform:scaleY(1)}}'
    '@keyframes v-lv{0%,100%{transform:scaleY(1)}50%{transform:scaleY(.5)}}'
    '@keyframes v-word{from{opacity:0;transform:translateY(6px)}to{opacity:1;transform:none}}'
    '@media (prefers-reduced-motion:reduce){.sail,.bar,.word{animation:none}}'
    '</style>')
splash_body = (splash_css + f'<g transform="translate(28 0)">{mark(WHITE, SPEC_D, cls=True)}</g>'
               f'<g transform="translate(19.2 66) scale(0.7)">{word(WHITE, "word")}</g>')
with open(os.path.join(SP, "vela-splash-animated.svg"), "w", encoding="utf-8") as f:
    f.write(svg("0 0 120 100", splash_body, "Vela betöltés"))
html = ('<!doctype html>\n<html lang="hu">\n<head>\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width,initial-scale=1">\n'
        '<title>Vela</title>\n<style>html,body{margin:0;height:100%;background:#0A0A0C}'
        'body{display:flex;align-items:center;justify-content:center}'
        '.logo{width:min(36vw,220px)}'
        '.st{position:fixed;left:0;right:0;bottom:48px;text-align:center;font:500 12px system-ui,sans-serif;letter-spacing:2px;color:#8A8A93;animation:v-word .6s ease-out 1.6s both}'
        '@keyframes v-word{from{opacity:0}to{opacity:1}}</style>\n</head>\n<body>\n'
        f'<svg class="logo" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 100" role="img" aria-label="Vela betöltés">{splash_body}</svg>\n'
        '<div class="st">ZENETÁR BETÖLTÉSE</div>\n</body>\n</html>\n')
with open(os.path.join(SP, "vela-splash.html"), "w", encoding="utf-8") as f:
    f.write(html)
for name, w, h, frac in (("splash-windows-1280x720", 1280, 720, 0.3), ("splash-android-1080x2400", 1080, 2400, 0.2),
                         ("splash-iphone-1290x2796", 1290, 2796, 0.2), ("splash-tablet-2048x1536", 2048, 1536, 0.25)):
    p = os.path.join(tmp, name + ".svg")
    with open(p, "w") as f:
        f.write(svg(f"0 0 {w} {h}", plate(w, h, st, 120, 100, frac), name))
    png(p, os.path.join(SP, "statikus", name + ".png"), w, h)

# ---------------------------------------------------------------- 04 UI elemek
U = d("04-ui-elemek")
loader = ('<style>.bar{transform-box:fill-box;transform-origin:50% 100%;animation:v-lv 1s ease-in-out infinite}'
          '.b2{animation-delay:-.25s}.b3{animation-delay:-.5s}.b4{animation-delay:-.75s}'
          '@keyframes v-lv{0%,100%{transform:scaleY(1)}50%{transform:scaleY(.35)}}'
          '@media (prefers-reduced-motion:reduce){.bar{animation:none}}</style>')
bars_up = ''.join(f'<rect class="bar b{i+1}" x="{4 + i*7}" y="4" width="4" height="24" rx="2" fill="{c}"/>' for i, c in enumerate(SPEC_D))
with open(os.path.join(U, "vela-loader.svg"), "w") as f:
    f.write(svg("0 0 36 32", loader + bars_up, "Betöltés"))
ind = ('<style>.bar{transform-box:fill-box;transform-origin:50% 100%;animation:v-lv .9s ease-in-out infinite}'
       '.b2{animation-delay:-.3s}.b3{animation-delay:-.6s}@keyframes v-lv{0%,100%{transform:scaleY(1)}50%{transform:scaleY(.3)}}'
       '@media (prefers-reduced-motion:reduce){.bar{animation:none}}</style>'
       '<rect class="bar b1" x="1" y="2" width="3" height="12" rx="1.5" fill="#F0C46A"/>'
       '<rect class="bar b2" x="6.5" y="2" width="3" height="12" rx="1.5" fill="#EC6F9B"/>'
       '<rect class="bar b3" x="12" y="2" width="3" height="12" rx="1.5" fill="#A78BFA"/>')
with open(os.path.join(U, "vela-playing-indicator.svg"), "w") as f:
    f.write(svg("0 0 16 16", ind, "Most szól"))
anim_mark = ('<style>.bar{transform-box:fill-box;transform-origin:50% 0;animation:v-lv 1.2s ease-in-out infinite}'
             '.b2{animation-delay:-.3s}.b3{animation-delay:-.6s}.b4{animation-delay:-.9s}'
             '.sail{transform-box:view-box;transform-origin:29.75px 54px;animation:v-sw 3.2s ease-in-out infinite}'
             '@keyframes v-lv{0%,100%{transform:scaleY(1)}50%{transform:scaleY(.5)}}'
             '@keyframes v-sw{0%,100%{transform:rotate(0)}50%{transform:rotate(-3deg)}}'
             '@media (prefers-reduced-motion:reduce){.bar,.sail{animation:none}}</style>')
with open(os.path.join(U, "vela-mark-animated-dark.svg"), "w") as f:
    f.write(svg("0 0 64 64", anim_mark + mark(WHITE, SPEC_D, cls=True), "Vela animált jel"))
with open(os.path.join(U, "vela-mark-animated-light.svg"), "w") as f:
    f.write(svg("0 0 64 64", anim_mark + mark(INK, SPEC_L, cls=True), "Vela animált jel, világos"))

shutil.rmtree(tmp)
print("kész")
