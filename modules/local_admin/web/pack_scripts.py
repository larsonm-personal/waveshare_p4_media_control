"""Embed only Webmin's public scripts, compressed for direct HTTPS delivery."""

import gzip
import re
import sys
from pathlib import Path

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


def pack(web):
    html = (web / "webmin.html").read_text(encoding="utf-8")
    if set(re.findall(r'<script src="/(\w+)\.js"', html)) != SOURCES.keys():
        raise ValueError("Check Webmin script URLs against the public script list")
    lines = ["#pragma once"]
    records = []
    for name, source in SOURCES.items():
        compressed = gzip.compress((web / f"{source}.js").read_bytes(), mtime=0)
        lines.append(f"constexpr unsigned char {source}_gz[] = {{")
        lines.extend(",".join(map(str, compressed[i : i + 32])) + "," for i in range(0, len(compressed), 32))
        lines.append("};")
        records.append(f'    {{"/{name}.js", {source}_gz, sizeof({source}_gz)}},')
    return "\n".join([*lines, "constexpr Script scripts[] = {", *records, "};", ""])


if __name__ == "__main__":
    Path(sys.argv[1]).write_text(pack(Path(__file__).parent), encoding="ascii")
