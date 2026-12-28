"""Convert saved Labelme polygons to a new private handset."""

import base64
import hashlib
import json
import math
import struct
import xml.etree.ElementTree as ET
from pathlib import Path

from .artwork import SVG, check_image
from .catalog import validate


def photo_dimensions(data: bytes) -> tuple[int, int]:
    if len(data) < 45 or data[:16] != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" or data[-8:] != b"IEND\xaeB\x60\x82":
        raise ValueError("Expected a PNG with a complete header and trailer")
    return struct.unpack(">II", data[16:24])


def drawing(width: int, height: int, buttons: list[dict]) -> bytes:
    """Make an editable SVG from the trace. The photograph stays with its owner."""
    root = ET.Element("svg", xmlns=SVG, width=str(width), height=str(height), viewBox=f"0 0 {width} {height}")
    ET.SubElement(
        root, "rect", id="case", width=str(width), height=str(height), rx=str(width // 10), fill="#19222b"
    )
    for key in buttons:
        points = key["polygon"]
        vertices = " ".join(f"{x},{y}" for x, y in points)
        ET.SubElement(
            root,
            "polygon",
            id="key-" + key["id"],
            points=vertices,
            fill="#364452",
            stroke="#080e14",
            attrib={"stroke-width": str(max(1, width // 240))},
        )
        xs, ys = zip(*points, strict=True)
        cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
        size = min(width / 22, (max(ys) - min(ys)) * 0.48, (max(xs) - min(xs)) * 1.25 / len(key["label"]))
        ET.SubElement(
            root,
            "text",
            x=f"{cx:g}",
            y=f"{cy + size * 0.34:g}",
            fill="#f6fafc",
            attrib={"font-family": "sans-serif", "text-anchor": "middle", "font-size": f"{size:.2f}"},
        ).text = key["label"]
    ET.indent(root)
    return ET.tostring(root, encoding="utf-8") + b"\n"


def coordinate(value: float, limit: int) -> int:
    if type(value) not in (int, float) or not math.isfinite(value) or not 0 <= value <= limit:
        raise ValueError("Invalid point in trace")
    return round(value)


def button(shape: dict, originals: dict, width: int, height: int) -> dict:
    if shape["shape_type"] != "polygon":
        raise ValueError("Draw one polygon per key")
    key = shape["label"]
    if not isinstance(key, str):
        raise ValueError("Use a button ID as the polygon label")
    default = {
        "id": key,
        "label": key.replace("_", " ").capitalize(),
        "unavailable": "Assign an action after checking the outline.",
    }
    points = [[coordinate(x, width), coordinate(y, height)] for x, y in shape["points"]]
    if not key or not 3 <= len(points) <= 64:
        raise ValueError("Each traced button needs an ID and 3 to 64 points")
    return {**originals.get(key, default), "polygon": points}


def trace(
    checker: Path,
    annotation: Path,
    photo: Path,
    folder: Path,
    device: str,
    name: str,
    like: Path | None = None,
) -> Path:
    labels = json.loads(annotation.read_bytes())
    data = photo.read_bytes()
    size = photo_dimensions(data)
    if size != (labels["imageWidth"], labels["imageHeight"]) or labels["imagePath"] != photo.name:
        raise ValueError("Use the original PNG beside its Labelme file")
    if labels.get("imageData") and base64.b64decode(labels["imageData"], validate=True) != data:
        raise ValueError("The traced image differs from the supplied PNG")
    originals = {}
    protocols = {}
    if like:
        source = validate(checker, like.read_bytes())
        if source["device"] != device:
            raise ValueError("Choose a profile for the same device role")
        originals = {b["id"]: b for b in source["buttons"]}
        protocols = {k: source[k] for k in ("ip", "ir") if k in source}
    buttons = [button(shape, originals, *size) for shape in labels["shapes"]]
    svg = drawing(*size, buttons)
    doc = {
        "version": 1,
        "id": folder.name,
        "name": name,
        "device": device,
        "revision": 1,
        "image": {
            "file": "face.svg",
            "width": size[0],
            "height": size[1],
            "sha256": hashlib.sha256(svg).hexdigest(),
            "source": "Vector drawing from private Labelme outlines.",
        },
        **protocols,
        "buttons": buttons,
    }
    body = json.dumps(doc, indent=2, ensure_ascii=True)
    validate(checker, body.encode("ascii"))
    check_image(doc["image"], svg)
    folder.mkdir(parents=True, exist_ok=False)
    (folder / "face.svg").write_bytes(svg)
    profile = folder / "profile.jsonc"
    profile.write_text(
        "// Replace unavailable with an action for each assigned key.\n" + body + "\n", encoding="ascii"
    )
    return profile
