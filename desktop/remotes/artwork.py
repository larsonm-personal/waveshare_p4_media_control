"""Self-contained vector artwork in the same coordinate system as the tap map."""

import hashlib
import re
import xml.etree.ElementTree as ET

SVG = "http://www.w3.org/2000/svg"
TAGS = {
    f"{{{SVG}}}{name}"
    for name in (
        "svg",
        "title",
        "desc",
        "defs",
        "style",
        "g",
        "path",
        "polygon",
        "polyline",
        "rect",
        "circle",
        "ellipse",
        "line",
        "text",
        "tspan",
        "linearGradient",
        "radialGradient",
        "stop",
    )
}
LOCAL_PAINT = re.compile(r"url\(#[a-zA-Z0-9_-]+\)")


def check_image(meta: dict, data: bytes) -> None:
    """Use the same SVG subset for packing, Webmin and the offline gallery."""
    if len(data) > 128 * 1024:
        raise ValueError("Remote SVG exceeds 128 KiB")
    if hashlib.sha256(data).hexdigest() != meta["sha256"]:
        raise ValueError("Image changed. Check the crop and trace again")
    text = data.decode("utf-8")
    if "<!DOCTYPE" in text or "<?xml-stylesheet" in text or "\x00" in text:
        raise ValueError("Use a self-contained SVG")
    try:
        root = ET.fromstring(text)
    except ET.ParseError as error:
        raise ValueError("Invalid remote SVG") from error
    width, height = meta["width"], meta["height"]
    if (
        root.tag != f"{{{SVG}}}svg"
        or root.get("width") != str(width)
        or root.get("height") != str(height)
        or root.get("viewBox") != f"0 0 {width} {height}"
    ):
        raise ValueError("SVG dimensions and viewBox must match the layout")
    for element in root.iter():
        if element.tag not in TAGS:
            raise ValueError("Use vector shapes and text only")
        for key, value in element.attrib.items():
            if key.lower().startswith("on") or key.endswith("href"):
                raise ValueError("SVG events and links are not supported")
            check_paint(value)
        if element.tag == f"{{{SVG}}}style":
            check_paint(element.text or "")


def check_paint(value: str) -> None:
    # Local gradient references are fine. Fonts, images and styles may
    # never fetch a file or bring embedded image bytes into a handset.
    value = LOCAL_PAINT.sub("", value).lower()
    if "url(" in value or "data:" in value or "@" in value or "\\" in value:
        raise ValueError("Use local SVG paint only")
