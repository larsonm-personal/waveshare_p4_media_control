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


def check_image(meta: dict, data: bytes) -> ET.Element:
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
    return root


def check_paint(value: str) -> None:
    # Local gradient references are fine. Fonts, images and styles may
    # never fetch a file or bring embedded image bytes into a handset.
    value = LOCAL_PAINT.sub("", value).lower()
    if "url(" in value or "data:" in value or "@" in value or "\\" in value:
        raise ValueError("Use local SVG paint only")


# Classify physical keys by stable ID. A translated label, custom assignment or
# learned command must not change which keys disappear from the handset.
APP_BUTTONS = {"netflix", "prime", "disney", "lg_channels", "news", "youtube", "sling", "alexa"}


def prepare_artwork(doc: dict, data: bytes, *, hide_app_buttons: bool) -> tuple[dict, bytes]:
    """Build the matching SVG and hit map without changing the source pair."""
    root = check_image(doc["image"], data)
    if not hide_app_buttons:
        return doc, data
    buttons = [b for b in doc["buttons"] if b["id"] not in APP_BUTTONS]
    if not buttons or len(buttons) == len(doc["buttons"]):
        return doc, data

    hidden = {"key-" + b["id"] for b in doc["buttons"] if b["id"] in APP_BUTTONS}
    # Stock drawings and the trace importer put each caption immediately
    # after its key polygon. Leave the case, model name and other keys alone.
    for parent in root.iter():
        children = list(parent)
        for i, shape in enumerate(children):
            if shape.get("id") not in hidden:
                continue
            parent.remove(shape)
            if shape.tag == f"{{{SVG}}}polygon" and i + 1 < len(children):
                caption = children[i + 1]
                if caption.tag == f"{{{SVG}}}text":
                    parent.remove(caption)

    ET.register_namespace("", SVG)
    svg = ET.tostring(root, encoding="utf-8")
    image = {**doc["image"], "sha256": hashlib.sha256(svg).hexdigest()}
    return {**doc, "image": image, "buttons": buttons}, svg
