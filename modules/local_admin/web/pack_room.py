"""Bundle the device dashboard for flash. Keep one request per asset type."""

import gzip
import hashlib
import re
import sys
from pathlib import Path

from dial_icons import build

WEB = Path(__file__).resolve().parent
ROOM = WEB.parent / "room"
DESKTOP = WEB.parents[2] / "desktop"


def source(name):
    if name.startswith("remote_") and name[7:] in {"face.js", "button_edits.js", "viewport.js"}:
        return DESKTOP / "remotes" / name[7:]
    if name in {"keyboard_usage.js", "shell.css"}:
        return DESKTOP / "firmware/shared" / name
    return ROOM / name if (ROOM / name).is_file() else WEB / name


def pack(output, lvgl):
    fonts = lvgl / "scripts/built_in_font"
    icons = output.with_name("dial-icons.woff")
    build(fonts / "FontAwesome5-Solid+Brands+Regular.woff", lvgl / "src/font/lv_symbol_def.h", icons)
    html = (ROOM / "room.html").read_text(encoding="ascii")
    scripts = re.findall(r'<script defer src="/([\w.]+)"></script>', html)
    styles = re.findall(r'<link rel="stylesheet" href="/([\w.]+)" />', html)
    script = b"\n;\n".join(source(name).read_bytes() for name in scripts)
    css = b"\n".join(source(name).read_bytes() for name in styles)
    version = hashlib.sha256(html.encode() + script + css).hexdigest()[:16]
    html = (
        html[: html.index('<link rel="stylesheet"')]
        + (
            f'<link rel="stylesheet" href="/room.css?v={version}">'
            f'<script defer src="/room.js?v={version}"></script>'
        )
        + html[html.index("</head>") :]
    )
    html = html.replace("__PUCK_BUILD__", version)
    assets = {
        "/": ("text/html", html.encode()),
        "/room.js": ("text/javascript", script),
        "/room.css": ("text/css", css),
        "/dial-icons.woff": ("font/woff", icons.read_bytes()),
        "/Montserrat-Medium.ttf": ("font/ttf", (fonts / "Montserrat-Medium.ttf").read_bytes()),
        "/OFL.txt": ("text/plain", (fonts / "font_license/Montserrat/OFL.txt").read_bytes()),
        "/LICENSE.txt": ("text/plain", (fonts / "font_license/FontAwesome5/LICENSE.txt").read_bytes()),
    }
    lines = [f'const VERSION: &str = "{version}";', "static ASSETS: &[Asset] = &["]
    for i, (url, (mime, raw)) in enumerate(assets.items()):
        filename = f"dashboard{i}.gz"
        output.with_name(filename).write_bytes(gzip.compress(raw, mtime=0))
        lines.append(f'    Asset {{ path: "{url}", mime: c"{mime}", body: include_bytes!("{filename}") }},')
    output.write_text("\n".join([*lines, "];", ""]), encoding="ascii")


if __name__ == "__main__":
    pack(*map(Path, sys.argv[1:]))
