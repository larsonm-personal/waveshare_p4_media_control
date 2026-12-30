"""Embed only Webmin's public scripts, compressed for direct HTTPS delivery."""

import gzip
import re
import sys
from pathlib import Path

from dial_icons import build

SOURCES = {
    "knob": "dial_knob",
    "dial": "dial_svg",
    "display": "display_editor",
    "ring": "ring_picker",
    "pages": "pages_editor",
    "scenes": "scenes_editor",
    "room": "room_editor",
    "device_choice": "device_choice",
    "ha": "ha_editor",
    "settings": "settings_editor",
    "webmin": "webmin",
}


def pack(output, lvgl):
    web = Path(__file__).parent
    html = (web / "webmin.html").read_text(encoding="utf-8")
    if set(re.findall(r'<script src="/(\w+)\.js"', html)) != SOURCES.keys():
        raise ValueError("Check Webmin script URLs against the public script list")
    fonts = lvgl / "scripts/built_in_font"
    icons = output.with_name("dial-icons.woff")
    build(fonts / "FontAwesome5-Solid+Brands+Regular.woff", lvgl / "src/font/lv_symbol_def.h", icons)
    lines = ["static ASSETS: &[Asset] = &["]

    def asset(path, source, mime, compress=False):
        data = source.read_bytes()
        if compress:
            data = gzip.compress(data, mtime=0)
        name = f"web{len(lines)}.bin"
        output.with_name(name).write_bytes(data)
        lines.append(
            f'    Asset {{ path: "{path}", mime: c"{mime}", gzip: {str(compress).lower()}, '
            f'body: include_bytes!("{name}") }},'
        )

    for name, source in SOURCES.items():
        asset(f"/{name}.js", web / f"{source}.js", "text/javascript", True)
    asset("/Montserrat-Medium.ttf", fonts / "Montserrat-Medium.ttf", "font/ttf", True)
    asset("/dial-icons.woff", icons, "font/woff")
    asset("/OFL.txt", fonts / "font_license/Montserrat/OFL.txt", "text/plain")
    asset("/FontAwesome-LICENSE.txt", fonts / "font_license/FontAwesome5/LICENSE.txt", "text/plain")
    output.write_text("\n".join([*lines, "];", ""]), encoding="ascii")


if __name__ == "__main__":
    pack(*map(Path, sys.argv[1:]))
