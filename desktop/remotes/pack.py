"""Build a bounded flash image from checked layouts. No equipment or credentials."""

import base64
import json
import struct
import zlib
from pathlib import Path

from .artwork import check_image
from .catalog import validate

# RMT2: four little-endian record lengths followed by the nonempty records in order.
ROLES = ("receiver", "tv", "disc", "shield")
CAPACITY = 256 * 1024


def record(doc: dict, svg: bytes) -> bytes:
    check_image(doc["image"], svg)
    layout = json.dumps(doc, separators=(",", ":"), ensure_ascii=True).encode("ascii")
    if len(layout) > 65536:
        raise ValueError("Remote layout exceeds 64 KiB")
    # The same coordinates occur in the hit map and SVG. Compress them as
    # one unit so one dictionary and checksum cover both documents.
    pair = struct.pack("<I", len(layout)) + layout + svg
    return struct.pack("<I", len(pair)) + zlib.compress(pair, level=9)


def drawings(data: bytes) -> dict:
    """Read only display data from our active pack, never the editable files."""
    if not data:
        return {}
    magic, *lengths = struct.unpack_from("<4s4I", data)
    if magic != b"RMT2" or sum(lengths) + 20 != len(data):
        raise ValueError("Invalid remote pack")
    result = {}
    at = 20
    for role, length in zip(ROLES, lengths, strict=True):
        if not length:
            continue
        pair = zlib.decompress(data[at + 4 : at + length])
        at += length
        (size,) = struct.unpack_from("<I", pair)
        doc = json.loads(pair[4 : 4 + size])
        svg = pair[4 + size :]
        result[role] = {
            "name": doc["name"],
            "image": doc["image"],
            "picture": "data:image/svg+xml;base64," + base64.b64encode(svg).decode("ascii"),
            "buttons": [{key: b[key] for key in ("label", "polygon")} for b in doc["buttons"]],
        }
    return result


def apply_overrides(doc: dict, overrides: dict) -> None:
    keys = {item["id"]: item for item in doc["buttons"]}
    for name, binding in overrides.items():
        if name not in keys:
            raise ValueError(f"Unknown button {name} on {doc['id']}")
        button = keys[name]
        button.pop("action", None)
        button.pop("unavailable", None)
        button.update(binding)


def selected(checker: Path, folder: Path, role: str, choice: dict) -> bytes:
    name = choice["profile"]
    path = folder / name
    doc = validate(checker, (path / "profile.jsonc").read_bytes())
    if doc["id"] != name or doc["device"] != role or doc["revision"] != choice["revision"]:
        raise ValueError(f"Wrong handset or revision for {role}")
    apply_overrides(doc, choice.get("overrides", {}))
    ids = {button["id"] for button in doc["buttons"]}
    if choice.get("ir", {}).get("commands", {}).keys() - ids:
        raise ValueError(f"Unknown IR button on {name}")
    return record(doc, (path / doc["image"]["file"]).read_bytes())


def pack(checker: Path, folder: Path, selections: dict) -> bytes:
    # The room reader checks IDs before path lookup and limits overrides to
    # the same typed binding fields as the stock profile.
    room = json.dumps({"remotes": selections}, ensure_ascii=True).encode("ascii")
    choices = validate(checker, room, "--room")
    records = [selected(checker, folder, role, choices[role]) if role in choices else b"" for role in ROLES]
    data = struct.pack("<4s4I", b"RMT2", *(len(part) for part in records)) + b"".join(records)
    if len(data) > CAPACITY:
        raise ValueError("Selected remotes exceed the 256 KiB partition")
    return data
