"""Build a bounded flash image from checked layouts. No equipment or credentials."""

import json
import struct
import zlib
from pathlib import Path

from .artwork import DEFAULT_HIDE_TAGS, prepare_artwork
from .catalog import picture, validate

# RMT2: four little-endian record lengths followed by the nonempty records in order.
ROLES = ("receiver", "tv", "disc", "shield")
CAPACITY = 256 * 1024


def record(doc: dict, data: bytes, *, hide_tags) -> bytes:
    doc, svg = prepare_artwork(doc, data, hide_tags=hide_tags)
    doc = {**doc, "buttons": [{k: v for k, v in b.items() if k != "tags"} for b in doc["buttons"]]}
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
            "picture": picture(svg),
            "buttons": [{key: b[key] for key in ("label", "polygon")} for b in doc["buttons"]],
        }
    return result


def read_selection(
    checker: Path, folder: Path, role: str, choice: dict, *, preview=False
) -> tuple[dict, bytes]:
    path = folder / choice["profile"]
    # The P4 and PC check the complete key set before filtering tagged keys.
    data = (
        json.dumps(choice, ensure_ascii=True).encode("ascii") + b"\n" + (path / "profile.jsonc").read_bytes()
    )
    doc = validate(checker, data, "--describe" if preview else "--bind", role)
    svg = (path / doc["image"]["file"]).read_bytes()
    return doc, svg


def selected(checker: Path, folder: Path, role: str, choice: dict) -> bytes:
    doc, svg = read_selection(checker, folder, role, choice)
    return record(doc, svg, hide_tags=choice.get("hide_tags", DEFAULT_HIDE_TAGS))


def pack(checker: Path, folder: Path, selections: dict, *, sources: dict[str, Path] | None = None) -> bytes:
    # The room reader checks IDs before path lookup and limits overrides to
    # the same typed binding fields as the stock profile.
    room = json.dumps({"remotes": selections}, ensure_ascii=True).encode("ascii")
    choices = validate(checker, room, "--room")
    # Resolve any staged profiles before publishing either half of a replacement.
    sources = sources or {}
    records = []
    for role in ROLES:
        if role not in choices:
            records.append(b"")
            continue
        choice = choices[role]
        root = sources.get(choice["profile"], folder)
        records.append(selected(checker, root, role, choice))
    data = struct.pack("<4s4I", b"RMT2", *(len(part) for part in records)) + b"".join(records)
    if len(data) > CAPACITY:
        raise ValueError("Selected remotes exceed the 256 KiB partition")
    return data
