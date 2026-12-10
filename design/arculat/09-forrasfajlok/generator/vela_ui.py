"""Közös Vela UI építőkockák a tervvászon artboardjaihoz és az ikonfájlokhoz."""

W = "#F4F4F5"
DEFS = ('<svg width="0" height="0" style="position: absolute" aria-hidden="true"><defs>'
        '<linearGradient id="vs" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#F0C46A"/><stop offset=".35" stop-color="#F5906B"/><stop offset=".7" stop-color="#EC6F9B"/><stop offset="1" stop-color="#A78BFA"/></linearGradient>'
        '</defs></svg>')

ICONS = {
    "automix": '<path d="M8 20 C26 20 38 44 56 44" fill="none" stroke="#F4F4F5" stroke-width="5" stroke-linecap="round"/><path d="M8 44 C26 44 38 20 56 20" fill="none" stroke="url(#vs)" stroke-width="5" stroke-linecap="round"/>',
    "shuffle": '<path d="M8 44 H17 C29 44 33 20 45 20 H54" fill="none" stroke="#F4F4F5" stroke-width="5" stroke-linecap="round"/><path d="M48 13 L55 20 L48 27" fill="none" stroke="#F4F4F5" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/><path d="M8 20 H17 C22 20 25 24 28 28 M35 36 C38 40 41 44 45 44 H54" fill="none" stroke="url(#vs)" stroke-width="5" stroke-linecap="round"/><path d="M48 37 L55 44 L48 51" fill="none" stroke="#A78BFA" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/><path d="M12 3 Q13 9 19 10 Q13 11 12 17 Q11 11 5 10 Q11 9 12 3 Z" fill="#F0C46A"/>',
    "continue": '<path d="M10 18 L27 32 L10 46 Z" fill="#F4F4F5" stroke="#F4F4F5" stroke-width="3" stroke-linejoin="round"/><rect x="33" y="20" width="4.5" height="24" rx="2.25" fill="#F0C46A"/><rect x="40.5" y="23" width="4.5" height="18" rx="2.25" fill="#F5906B" opacity=".85"/><rect x="48" y="26" width="4.5" height="12" rx="2.25" fill="#EC6F9B" opacity=".7"/><rect x="55.5" y="29" width="4.5" height="6" rx="2.25" fill="#A78BFA" opacity=".55"/>',
    "discover": '<path d="M32 6 L37.5 26.5 L32 32 L26.5 26.5 Z" fill="#F0C46A"/><path d="M58 32 L37.5 37.5 L32 32 L37.5 26.5 Z" fill="#F4F4F5"/><path d="M32 58 L26.5 37.5 L32 32 L37.5 37.5 Z" fill="#F4F4F5" opacity=".8"/><path d="M6 32 L26.5 26.5 L32 32 L26.5 37.5 Z" fill="#F4F4F5" opacity=".6"/>',
    "lyrics": '<g stroke-width="4.5" stroke-linecap="round"><path d="M12.7 16 H40" stroke="#F4F4F5"/><path d="M17.3 24 H52" stroke="#F4F4F5"/><path d="M22 32 H56" stroke="url(#vs)"/><path d="M26.7 40 H46" stroke="#F4F4F5" stroke-opacity=".45"/><path d="M31.3 48 H38" stroke="#F4F4F5" stroke-opacity=".45"/></g>',
    "connect": '<path d="M7 21 L20 48 L20 25 Z" fill="#F4F4F5" stroke="#F4F4F5" stroke-width="2" stroke-linejoin="round"/><path d="M29 26 A12 12 0 0 1 29 46" fill="none" stroke="#F0C46A" stroke-width="4.5" stroke-linecap="round"/><path d="M37 19 A21 21 0 0 1 37 53" fill="none" stroke="#EC6F9B" stroke-width="4.5" stroke-linecap="round"/><path d="M45 12 A30 30 0 0 1 45 60" fill="none" stroke="#A78BFA" stroke-width="4.5" stroke-linecap="round"/>',
    "eq": '<path d="M16 10 V54 M32 10 V54 M48 10 V54" stroke="#3F3F46" stroke-width="4" stroke-linecap="round"/><path d="M16 38 C24 38 24 20 32 20 S40 32 48 32" fill="none" stroke="#F4F4F5" stroke-opacity=".7" stroke-width="2"/><circle cx="16" cy="38" r="6" fill="#F0C46A"/><circle cx="32" cy="20" r="6" fill="#EC6F9B"/><circle cx="48" cy="32" r="6" fill="#A78BFA"/>',
    "bitperfect": '<rect x="14" y="14" width="36" height="36" rx="8" fill="none" stroke="#F4F4F5" stroke-width="4"/><path d="M7 24 H14 M7 32 H14 M7 40 H14 M50 24 H57 M50 32 H57 M50 40 H57" stroke="#F4F4F5" stroke-width="3.5" stroke-linecap="round"/><path d="M22 33 L29 40 L42 25" fill="none" stroke="url(#vs)" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>',
    "smartlist": '<path d="M10 18 H38 M10 30 H38 M10 42 H26" stroke="#F4F4F5" stroke-width="5" stroke-linecap="round"/><path d="M47 28 Q48.6 40.4 61 42 Q48.6 43.6 47 56 Q45.4 43.6 33 42 Q45.4 40.4 47 28 Z" fill="url(#vs)"/>',
    "offline": '<path d="M32 9 V37 M22 27 L32 37 L42 27" fill="none" stroke="#F4F4F5" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/><path d="M12 42 V50 H52 V42" fill="none" stroke="url(#vs)" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>',
    "analysis": '<circle cx="32" cy="32" r="28" fill="none" stroke="#F4F4F5" stroke-opacity=".2" stroke-width="2.5"/><path d="M32 4 A28 28 0 0 1 60 32" fill="none" stroke="#F4F4F5" stroke-width="3" stroke-linecap="round"/><rect x="14" y="26" width="4" height="12" rx="2" fill="#F0C46A"/><rect x="21" y="20" width="4" height="24" rx="2" fill="#F0C46A"/><rect x="28" y="14" width="4" height="36" rx="2" fill="#F5906B"/><rect x="35" y="18" width="4" height="28" rx="2" fill="#EC6F9B"/><rect x="42" y="23" width="4" height="18" rx="2" fill="#A78BFA"/><rect x="49" y="27" width="4" height="10" rx="2" fill="#A78BFA"/>',
}


def ic(name, size=20, extra=""):
    return f'<svg width="{size}" height="{size}" viewBox="0 0 64 64" aria-hidden="true"{extra}>{ICONS[name]}</svg>'


MARK = ('<path d="M8.75 10 L29.75 54 L29.75 18 Z" fill="#F4F4F5" stroke="#F4F4F5" stroke-width="2" stroke-linejoin="round"/>'
        '<rect x="35.75" y="17.2" width="4" height="32.6" rx="2" fill="#F0C46A"/><rect x="41.25" y="15.1" width="4" height="23.2" rx="2" fill="#F5906B"/>'
        '<rect x="46.75" y="13.1" width="4" height="13.7" rx="2" fill="#EC6F9B"/><rect x="52.25" y="11" width="4" height="4.3" rx="2" fill="#A78BFA"/>')
WORD = ('<g fill="none" stroke="#F4F4F5" stroke-width="5.5" stroke-linecap="round" stroke-linejoin="round">'
        '<path d="M3 12 L14 40 L25 12"/><path d="M35.5 26 H62.5 A13.5 13.5 0 1 0 58.5 35.5"/><path d="M74.5 3 V40"/>'
        '<path d="M86.5 26 A13.5 13.5 0 1 0 113.5 26 A13.5 13.5 0 1 0 86.5 26"/><path d="M113.5 12.5 V40"/></g>')
GLYPH = ('<path d="M6 7 L15 25 L15 10 Z" fill="#F4F4F5" stroke="#F4F4F5" stroke-width="1.2" stroke-linejoin="round"/>'
         '<rect x="17.5" y="9.8" width="2.6" height="12.4" rx="1.3" fill="#F0C46A"/><rect x="21.3" y="8.6" width="2.6" height="7.6" rx="1.3" fill="#EC6F9B"/>'
         '<rect x="25.1" y="7.4" width="2.6" height="3.2" rx="1.3" fill="#A78BFA"/>')


def lockup(w=94, h=34):
    return f'<svg width="{w}" height="{h}" viewBox="0 0 177 64" role="img" aria-label="Vela">{MARK}<g transform="translate(76 14.4) scale(0.82)">{WORD}</g></svg>'


def stacked(w=120):
    h = round(w * 100 / 120)
    return f'<svg width="{w}" height="{h}" viewBox="0 0 120 100" role="img" aria-label="Vela"><g transform="translate(28 0)">{MARK}</g><g transform="translate(19.2 66) scale(0.7)">{WORD}</g></svg>'


# borítók (gradiens mintázatok)
COV = {
    "tenger": "radial-gradient(circle at 30% 70%, #9AD1FF 0 10%, transparent 11%), linear-gradient(170deg, #12324F, #071624)",
    "orak": "radial-gradient(circle at 70% 30%, #F6D58E 0 14%, transparent 15%), linear-gradient(160deg, #B9772F, #4A2C10 70%, #1E140A)",
    "kek": "repeating-linear-gradient(90deg, #1E3A8A 0 14px, #2563EB 14px 18px), #1E3A8A",
    "kamara": "radial-gradient(circle at 50% 50%, #E7E5E4 0 22%, #1C1917 23% 26%, #E7E5E4 27% 30%, transparent 31%), #44403C",
    "por": "linear-gradient(0deg, #7C2D12 0 30%, transparent 30%), linear-gradient(180deg, #FDBA74, #EA580C)",
    "nyar": "conic-gradient(from 45deg, #F472B6, #A78BFA, #22D3EE, #F472B6)",
    "erdo": "radial-gradient(circle at 50% 40%, #FDE68A 0 18%, transparent 19%), linear-gradient(180deg, #14532D, #052E16)",
    "szurke": "linear-gradient(135deg, #3F3F46, #18181B)",
}


def mixcover(title, c1, c2, label="NAPI MIX", radius=10, extra=""):
    return (f'<div style="position: relative; aspect-ratio: 1; border-radius: {radius}px; overflow: hidden; background: linear-gradient(160deg, {c1}, {c2}){extra}">'
            '<svg viewBox="0 0 100 100" width="100%" height="100%" aria-hidden="true" style="display: block"><path d="M14 12 L50 86 L50 26 Z" fill="#FFFFFF" fill-opacity=".17"/>'
            '<rect x="58" y="24" width="7" height="52" rx="3.5" fill="#FFFFFF" fill-opacity=".55"/><rect x="68" y="20" width="7" height="36" rx="3.5" fill="#FFFFFF" fill-opacity=".4"/>'
            '<rect x="78" y="17" width="7" height="20" rx="3.5" fill="#FFFFFF" fill-opacity=".28"/></svg>'
            f'<span style="position: absolute; left: 12px; bottom: 32px; font-size: 10px; letter-spacing: 1.2px; color: rgba(255,255,255,0.8)">{label}</span>'
            f'<span style="position: absolute; left: 12px; bottom: 10px; font-size: 17px; font-weight: 700; color: #FFFFFF">{title}</span></div>')


BASE_CSS = ("body{margin:0}*{box-sizing:border-box}"
            "svg.i{width:18px;height:18px;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round;flex-shrink:0}"
            ".q{display:inline-flex;align-items:center;height:20px;padding:0 7px;border-radius:4px;font:500 11px/1 'JetBrains Mono',monospace;border:1px solid;white-space:nowrap}"
            ".hr{color:#F0C46A;background:rgba(240,196,106,.10);border-color:rgba(240,196,106,.35)}"
            ".dsd{color:#C4B5FD;background:rgba(196,181,253,.10);border-color:rgba(196,181,253,.35)}"
            ".cd{color:#D4D4D8;background:rgba(255,255,255,.06);border-color:rgba(255,255,255,.18)}"
            ".ok{color:#86EFAC;background:rgba(74,222,128,.10);border-color:rgba(74,222,128,.35)}"
            ".warn{color:#FBBF77;background:rgba(251,191,119,.10);border-color:rgba(251,191,119,.35)}"
            ".m{font:500 12px 'JetBrains Mono',monospace}"
            ".ib{width:40px;height:40px;border-radius:50%;border:0;background:transparent;color:#D4D4D8;display:flex;align-items:center;justify-content:center;cursor:pointer;padding:0}"
            ".btn{height:38px;padding:0 16px;border-radius:8px;border:1px solid rgba(255,255,255,.16);background:transparent;color:#F4F4F5;font:500 13px Inter,sans-serif;cursor:pointer;display:inline-flex;align-items:center;gap:8px}"
            ".pri{background:#F4F4F5;color:#0A0A0C;border-color:#F4F4F5}"
            ".card{background:#111114;border:1px solid rgba(255,255,255,.07);border-radius:12px;padding:20px}"
            ".chip{height:34px;padding:0 14px;border-radius:999px;border:1px solid rgba(255,255,255,.14);background:transparent;color:#D4D4D8;font:500 13px Inter,sans-serif;cursor:pointer;display:inline-flex;align-items:center;gap:8px;white-space:nowrap}"
            ".chip.on{background:#F4F4F5;color:#0A0A0C;border-color:#F4F4F5}"
            ".tg{width:36px;height:20px;border-radius:999px;background:#3F3F46;position:relative;display:inline-block;border:0;padding:0;cursor:pointer;flex-shrink:0}"
            ".tg span{position:absolute;top:2px;left:2px;width:16px;height:16px;border-radius:50%;background:#F4F4F5}"
            ".tg.on{background:#4ADE80}.tg.on span{left:18px}"
            ".fl{display:flex;flex-direction:column;gap:6px;font-size:12px;color:#A1A1AA}"
            ".in{height:40px;border-radius:8px;border:1px solid rgba(255,255,255,.12);background:#0C0C0E;color:#F4F4F5;font:14px Inter,sans-serif;padding:0 12px;width:100%}"
            ".nv{display:flex;align-items:center;gap:12px;padding:9px 12px;border-radius:8px;color:#A1A1AA;text-decoration:none;font-size:14px}"
            ".nv:hover{background:#1B1B1F;color:#F4F4F5}"
            ".sh{font-size:11px;letter-spacing:1.5px;text-transform:uppercase;color:#8A8A93;padding:18px 12px 6px}"
            "a{color:#F0C46A}a:hover{color:#ffffff}")

FONTS = '<link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&family=JetBrains+Mono:wght@500&display=swap" rel="stylesheet">'


def page(title, body, height, width=1440, extra_css=""):
    return f'''<!doctype html>
<html lang="hu">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
{FONTS}
<style>
{BASE_CSS}{extra_css}
</style>
</helmet>
{body}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{width},"height":{height}}}}}'>
class Component extends DCLogic {{
renderVals() {{
return {{}};
}}
}}
</script>
</body>
</html>
'''
