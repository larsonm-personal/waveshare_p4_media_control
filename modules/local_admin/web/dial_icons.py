"""Build the dial's web font from LVGL's symbol definitions and source artwork."""

import re
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont


def symbols(header):
    # LVGL defines each symbol as a UTF-8 string of escaped bytes.
    definitions = re.findall(
        r'#define\s+LV_SYMBOL_(\w+)\s+"((?:\\x[\da-fA-F]{2})+)"', header.read_text(encoding="utf-8")
    )
    return {
        ord(bytes.fromhex(value.replace("\\x", "")).decode())
        for name, value in definitions
        if name not in {"BULLET", "DUMMY"}
    }


def build(source, header, output):
    codes = symbols(header)
    font = TTFont(source, recalcTimestamp=False)
    if 0xF293 not in codes or not codes.issubset(font.getBestCmap()):
        raise ValueError("LVGL symbols do not match the icon font")
    options = subset.Options()
    options.drop_tables.append("FFTM")
    selection = subset.Subsetter(options=options)
    selection.populate(unicodes=codes)
    selection.subset(font)

    # The original family name is reserved. Keep the copyright and version.
    names = {
        1: "Puck Symbols",
        2: "Regular",
        3: "PuckSymbols-Regular",
        4: "Puck Symbols",
        6: "PuckSymbols-Regular",
    }
    for record in font["name"].names:
        if record.nameID in names:
            record.string = names[record.nameID].encode(record.getEncoding())
    font.save(output)


if __name__ == "__main__":
    build(*map(Path, sys.argv[1:]))
