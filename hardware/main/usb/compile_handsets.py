"""Embed the original editable files, before room overrides and hidden keys."""

import hashlib
import json
import re
import sys
import zlib
from pathlib import Path


def compile_handsets(files):
    lines = ["#pragma once"]
    records = []
    for index, folder in enumerate(sorted({path.parent for path in files})):
        profile = (folder / "profile.jsonc").read_bytes()
        face = (folder / "face.svg").read_bytes()
        if not 0 < len(profile) <= 65536 or not 0 < len(face) <= 131072:
            raise ValueError(f"Handset too large or empty in {folder}")
        doc = json.loads(re.sub(rb"(?m)^\s*//.*$", b"", profile))
        if not re.fullmatch("[a-z0-9_-]{1,64}", folder.name) or doc["id"] != folder.name:
            raise ValueError(f"Unexpected handset ID in {folder}")
        image = doc["image"]
        if image["file"] != "face.svg" or hashlib.sha256(face).hexdigest() != image["sha256"]:
            raise ValueError(f"Drawing does not match the profile in {folder}")

        # Compress the shared coordinates together. Preserve comments and exact SVG bytes.
        packed = zlib.compress(profile + face, level=9)
        lines.append(f"constexpr unsigned char pair{index}[] = {{")
        lines.extend(
            ",".join(map(str, packed[offset : offset + 32])) + "," for offset in range(0, len(packed), 32)
        )
        lines.append("};")
        records.append(
            f'    {{"{folder.name}", pair{index}, sizeof(pair{index}), {len(profile)}, {len(face)}}},'
        )
    if not records:
        raise ValueError("Missing factory handsets")
    return "\n".join([*lines, "constexpr FactoryPair handsets[] = {", *records, "};", ""])


if __name__ == "__main__":
    Path(sys.argv[1]).write_text(compile_handsets(map(Path, sys.argv[2:])), encoding="ascii")
