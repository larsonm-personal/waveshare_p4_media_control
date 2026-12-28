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


DEFAULT_HIDE_TAGS = ("app_shortcut",)


def _cuts(buttons, hidden):
    """Project the original hit map onto Y, retaining every partly visible row."""
    spans = []
    for button in buttons:
        ys = [y for _, y in button["polygon"]]
        spans.append((min(ys), max(ys), "key-" + button["id"] not in hidden))
    rows = []
    for top, bottom, visible in sorted(spans):
        if rows and top < rows[-1][1]:
            left, right, keep = rows[-1]
            rows[-1] = (left, max(right, bottom), keep or visible)
        else:
            rows.append((top, bottom, visible))

    i = 0
    while i < len(rows):
        if rows[i][2]:
            i += 1
            continue
        first = i
        while i < len(rows) and not rows[i][2]:
            i += 1
        top, bottom = rows[first][0], rows[i - 1][1]
        margins = []
        if first:
            margins.append(top - rows[first - 1][1])
        if i < len(rows):
            margins.append(rows[i][0] - bottom)
        yield bottom, bottom - top + min(margins)


def _fit_footer(root, doc):
    """Fit plain text before closing button rows, as in image_remote::fitFooter."""
    height = doc["image"]["height"]
    footer = root.find("{*}g[@id='footer']")
    if (
        footer is None
        or not len(footer)
        or "transform" in footer.attrib
        or root.find("{*}g[@id='case']") is None
    ):
        return height
    previous = max(y for key in doc["buttons"] for _, y in key["polygon"])
    gap = max(1, doc["image"]["width"] // 40)
    cursor = previous + 3 * gap
    baselines = []
    for line in footer:
        if (
            line.tag != f"{{{SVG}}}text"
            or len(line)
            or {"transform", "dy", "rotate"}.intersection(line.attrib)
            or not all(re.fullmatch("[0-9]{1,4}", line.get(k, "")) for k in ("y", "font-size"))
        ):
            return height
        y, size = int(line.get("y")), int(line.get("font-size"))
        # One em above the baseline, a fifth below, then the interline gap.
        baseline = cursor + size
        if not size or y <= previous or baseline > y:
            return height
        baselines.append(baseline)
        cursor = baseline + (size + 4) // 5 + gap
        previous = y
    fitted = cursor + 3 * gap
    if fitted >= height:
        return height
    for line, baseline in zip(footer, baselines, strict=True):
        line.set("y", str(baseline))
    return fitted


def _compact(root, doc, buttons, hidden, fitted):
    cuts = list(_cuts(doc["buttons"], hidden)) if hidden else []
    if not cuts and fitted == doc["image"]["height"]:
        return doc["image"], buttons
    offsets = {}
    moved = []
    for button in buttons:
        points = button["polygon"]
        shift = sum(size for end, size in cuts if points[0][1] >= end)
        offsets["key-" + button["id"]] = shift
        moved.append({**button, "polygon": [[x, y - shift] for x, y in points]})
    removed = sum(size for _, size in cuts)
    height = fitted - removed

    def transform(node, prefix):
        node.set("transform", (prefix + " " + node.get("transform", "")).rstrip())

    def reposition(parent, shift=0):
        for node in parent:
            tag = node.tag.split("}")[-1]
            if tag in ("defs", "style", "title", "desc"):
                continue
            anchor = node.get("id")
            if anchor == "case":
                transform(node, f"scale(1 {height / doc['image']['height']:.6f})")
                continue
            shift = removed if anchor == "footer" else offsets.get(anchor, shift)
            if tag == "g":
                reposition(node, shift)
            elif shift and tag == "text" and "y" in node.attrib:
                # The P4 text painter reads absolute baselines.
                node.set("y", f"{float(node.get('y')) - shift:g}")
            elif shift:
                transform(node, f"translate(0 -{shift})")

    reposition(root)
    root.set("height", str(height))
    root.set("viewBox", f"0 0 {doc['image']['width']} {height}")
    return {**doc["image"], "height": height}, moved


def prepare_artwork(doc: dict, data: bytes, *, hide_tags=DEFAULT_HIDE_TAGS) -> tuple[dict, bytes]:
    """Filter by physical key tags after validating the complete drawing and bindings."""
    root = check_image(doc["image"], data)
    anchors = set()
    for node in root.iter():
        anchor = node.get("id", "")
        if anchor.startswith("key-"):
            if anchor in anchors or any(
                child is not node and child.get("id", "").startswith("key-") for child in node.iter()
            ):
                raise ValueError("Duplicate or nested SVG key")
            anchors.add(anchor)
    tagged = {"key-" + b["id"]: b["tags"] for b in doc["buttons"] if b.get("tags")}
    if tagged.keys() - anchors:
        raise ValueError("Missing SVG artwork for a tagged button")
    hidden = {anchor for anchor, tags in tagged.items() if not set(hide_tags).isdisjoint(tags)}
    fitted = _fit_footer(root, doc)
    if not hidden and fitted == doc["image"]["height"]:
        return doc, data
    buttons = [b for b in doc["buttons"] if "key-" + b["id"] not in hidden]
    if not buttons:
        raise ValueError("Keep at least one button visible")

    # Stock drawings and the trace importer put each caption immediately
    # after its key polygon.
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

    image, buttons = _compact(root, doc, buttons, hidden, fitted)
    ET.register_namespace("", SVG)
    svg = ET.tostring(root, encoding="utf-8")
    image = {**image, "sha256": hashlib.sha256(svg).hexdigest()}
    return {**doc, "image": image, "buttons": buttons}, svg
