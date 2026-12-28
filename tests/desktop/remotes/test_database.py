"""Exercise the shipped artwork and a small private trace through the real reader."""

import base64
import hashlib
import json
import os
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

from desktop.remotes.artwork import check_image, prepare_artwork
from desktop.remotes.catalog import PROFILES, load, preview, validate
from desktop.remotes.trace import trace

CHECKER = Path(os.environ["PUCK_REMOTE_CHECKER"])
PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="


def drawing(profile):
    return base64.b64decode(profile["picture"].split(",", 1)[1])


def key_shapes(root):
    shapes = {}
    for elem in root.iter():
        if not elem.get("id", "").startswith("key-"):
            continue
        polygon = elem.find("{*}polygon") if elem.tag.endswith("}g") else elem
        shapes[elem.attrib["id"]] = polygon.attrib["points"]
    return shapes


class Database(unittest.TestCase):
    def test_artwork_matches_every_outline(self):
        profiles = {p["id"]: p for p in load(CHECKER, PROFILES)}
        self.assertTrue(
            {
                "denon-rc1262",
                "lg-ai-mr26ga-us",
                "lg-mr23gn-us",
                "panasonic-n2qayb001206",
                "panasonic-n2qaya000217",
                "shield-2019",
            }
            <= profiles.keys()
        )
        for name, p in profiles.items():
            with self.subTest(profile=name):
                self.assertEqual({f.name for f in (PROFILES / name).iterdir()}, {"profile.jsonc", "face.svg"})
                art = ET.parse(PROFILES / name / "face.svg")
                painted = key_shapes(art.getroot())
                regions = {
                    "key-" + b["id"]: " ".join(f"{x},{y}" for x, y in b["polygon"]) for b in p["buttons"]
                }
                self.assertEqual(painted, regions)

    def test_plain_footer_spacing_and_consistent_previews(self):
        for gallery in load(CHECKER, PROFILES):
            folder = PROFILES / gallery["id"]
            source = validate(CHECKER, (folder / "profile.jsonc").read_bytes(), "--describe")
            svg = (folder / "face.svg").read_bytes()
            original = ET.fromstring(svg).find("{*}g[@id='footer']")
            self.assertEqual(gallery["buttons"], source["buttons"])
            self.assertLess(gallery["image"]["height"], source["image"]["height"])
            for tags in ([], ["app_shortcut", "numeric_keypad"]):
                with self.subTest(profile=gallery["id"], tags=tags):
                    layout, data = prepare_artwork(source, svg, hide_tags=tags)
                    root = check_image(layout["image"], data)
                    footer = root.find("{*}g[@id='footer']")
                    self.assertEqual(len(footer), len(original))
                    bottom = max(y for key in layout["buttons"] for _, y in key["polygon"])
                    for idx, (line, old) in enumerate(zip(footer, original, strict=True)):
                        self.assertEqual(line.text, old.text)
                        self.assertEqual(line.attrib | {"y": old.get("y")}, old.attrib)
                        y, size = int(line.get("y")), int(line.get("font-size"))
                        self.assertEqual(y - size - bottom, 12 if idx else 36)
                        bottom = y + (size + 4) // 5
                    self.assertEqual(layout["image"]["height"] - bottom, 48)
                    filtered, art = prepare_artwork(gallery, drawing(gallery), hide_tags=tags)
                    self.assertEqual(filtered["buttons"], layout["buttons"])
                    self.assertEqual(filtered["image"]["height"], layout["image"]["height"])
                    self.assertEqual(
                        ET.tostring(ET.fromstring(art).find("{*}g[@id='footer']")), ET.tostring(footer)
                    )

    def test_preserve_custom_footers(self):
        folder = PROFILES / "shield-2019"
        source = validate(CHECKER, (folder / "profile.jsonc").read_bytes(), "--describe")
        svg = (folder / "face.svg").read_bytes()
        for before, after in (
            (b'id="case"', b'id="body-art"'),
            (b'id="footer"', b'id="art"'),
            (b'id="footer">', b'id="footer"><path/>'),
            (b'y="2071"', b'y="2024"'),
            (b'y="2071"', b'y="2071" transform="rotate(45)"'),
            (b'y="2071"', b'y="2071px"'),
        ):
            data = svg.replace(before, after)
            self.assertNotEqual(data, svg)
            source["image"]["sha256"] = hashlib.sha256(data).hexdigest()
            self.assertEqual(prepare_artwork(source, data, hide_tags=[]), (source, data))

    def test_app_buttons_and_their_captions_leave_together(self):
        lg = {"netflix", "prime", "disney", "lg_channels"}
        shortcuts = {
            "lg-ai-mr26ga-us": lg | {"news", "youtube"},
            "lg-mr23gn-us": lg | {"sling", "alexa"},
            "panasonic-n2qayb001206": {"netflix"},
            "shield-2019": {"netflix"},
        }
        for profile in load(CHECKER, PROFILES):
            name = profile["id"]
            with self.subTest(profile=name):
                svg = drawing(profile)
                hidden = shortcuts.get(name, set())
                original = {key["id"]: key for key in profile["buttons"]}
                layout, data = prepare_artwork(profile, svg, hide_tags=["app_shortcut"])
                self.assertEqual({key["id"] for key in layout["buttons"]}, original.keys() - hidden)
                art = check_image(layout["image"], data)
                self.assertEqual(
                    key_shapes(art).keys(),
                    {"key-" + key for key in original.keys() - hidden},
                )
                labels = {"".join(node.itertext()).casefold() for node in art.findall(".//{*}text")}
                for key in hidden:
                    self.assertNotIn(original[key]["label"].casefold(), labels)
                self.assertEqual(data == svg, not hidden)
                self.assertEqual(prepare_artwork(profile, svg, hide_tags=[]), (profile, svg))

    def test_visibility_is_physical_and_any_tag_matches(self):
        profiles = load(CHECKER, PROFILES)
        tags = set()
        for p in profiles:
            svg = drawing(p)
            all_tags = {t for b in p["buttons"] for t in b.get("tags", [])}
            tags.update(all_tags)
            for hide in [[t] for t in all_tags] + [list(all_tags)]:
                expected = [b for b in p["buttons"] if set(hide).isdisjoint(b.get("tags", []))]
                view, data = prepare_artwork(p, svg, hide_tags=hide)
                self.assertEqual([b["id"] for b in view["buttons"]], [b["id"] for b in expected])
                for before, after in zip(expected, view["buttons"], strict=True):
                    points = zip(before["polygon"], after["polygon"], strict=True)
                    shifts = {(x - a, y - b) for (x, y), (a, b) in points}
                    self.assertEqual(len(shifts), 1)
                    dx, dy = shifts.pop()
                    self.assertEqual(dx, 0)
                    self.assertGreaterEqual(dy, 0)
                    self.assertLessEqual(dy, p["image"]["height"] - view["image"]["height"])
                self.assertEqual(
                    key_shapes(check_image(view["image"], data)).keys(), {"key-" + b["id"] for b in expected}
                )
        self.assertEqual(len(tags), 11)
        lg = next(p for p in profiles if p["id"] == "lg-mr23gn-us")
        svg = drawing(lg)
        view, data = prepare_artwork(lg, svg, hide_tags=["voice"])
        self.assertNotIn(b"Alexa", data)
        self.assertIn(b"NETFLIX", data)
        self.assertEqual(len(lg["buttons"]) - len(view["buttons"]), 2)
        for key in lg["buttons"]:
            key["tags"] = ["color_key"]
        with self.assertRaisesRegex(ValueError, "at least one"):
            prepare_artwork(lg, svg, hide_tags=["color_key"])
        with self.assertRaisesRegex(ValueError, "Missing SVG"):
            lg["buttons"][0]["id"] = "missing"
            prepare_artwork(lg, svg, hide_tags=[])

    def test_collapse_respects_partial_rows_and_preserves_source(self):
        profiles = {p["id"]: p for p in load(CHECKER, PROFILES)}
        for name, tag, removed in (
            ("lg-mr23gn-us", "numeric_keypad", 333),
            ("lg-mr23gn-us", "color_key", 73),
            ("panasonic-n2qaya000217", "numeric_keypad", 328),
            ("panasonic-n2qayb001206", "numeric_keypad", 0),
            ("denon-rc1262", "preset", 152),
            ("lg-ai-mr26ga-us", "app_shortcut", 300),
        ):
            profile = profiles[name]
            original = json.dumps(profile)
            svg = drawing(profile)
            view, result = prepare_artwork(profile, svg, hide_tags=[tag])
            self.assertEqual(view["image"]["height"], profile["image"]["height"] - removed)
            check_image(view["image"], result)
            self.assertEqual(json.dumps(profile), original)
            self.assertEqual(prepare_artwork(profile, svg, hide_tags=[]), (profile, svg))

    def test_embedded_rasters_and_linked_resources_are_not_vector_art(self):
        for element in (
            '<image href="data:image/png;base64,abc"/>',
            "<foreignObject/>",
            '<path fill="url(https://example.invalid/paint)"/>',
            '<style>@import "theme.css"</style>',
            '<rect onclick="click()"/>',
        ):
            svg = (
                '<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1" viewBox="0 0 1 1">'
                f"{element}</svg>"
            ).encode()
            meta = {"width": 1, "height": 1, "sha256": hashlib.sha256(svg).hexdigest()}
            with self.subTest(element=element), self.assertRaises(ValueError):
                check_image(meta, svg)

    def test_c6h_short_presses(self):
        p = next(p for p in load(CHECKER, PROFILES) if p["id"] == "lg-ai-mr26ga-us")
        self.assertEqual(p["device"], "tv")
        keys = {b["id"]: b for b in p["buttons"]}
        # Input and mute are hold labels, not separate keys on the US MR26GA.
        self.assertFalse(keys.keys() & {"input", "mute"})
        for key in ("home_hub", "home", "more", "volume_up", "volume_down", "channel_up", "channel_down"):
            self.assertEqual(keys[key]["action"], {"action": "remote.key", "key": key})
        self.assertIn("unavailable", keys["heart"])
        self.assertTrue({"news", "youtube"} <= keys.keys())

    def test_menu_variants(self):
        profiles = load(CHECKER, PROFILES)
        keys = {p["id"]: {b["id"] for b in p["buttons"]} for p in profiles}
        self.assertEqual(
            keys["panasonic-n2qayb001206"] & {"top_menu", "popup_menu", "disc_menu"},
            {"top_menu", "popup_menu"},
        )
        self.assertEqual(
            keys["panasonic-n2qaya000217"] & {"top_menu", "popup_menu", "disc_menu"}, {"disc_menu"}
        )


class PrivateTrace(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.photo = self.root / "remote.png"
        self.photo.write_bytes(base64.b64decode(PNG))
        self.folder = self.root / "my-remote"
        self.labels = {
            "imagePath": "remote.png",
            "imageData": PNG,
            "imageWidth": 1,
            "imageHeight": 1,
            "shapes": [
                {"label": "ok", "shape_type": "polygon", "points": [[0, 0], [1, 0], [1, 1], [0.1, 1]]}
            ],
        }

    def convert(self, like=None):
        source = self.root / "outline.json"
        source.write_text(json.dumps(self.labels), encoding="ascii")
        return trace(CHECKER, source, self.photo, self.folder, "tv", "My </script> photo", like)

    def test_import_is_inert(self):
        self.convert()
        (p,) = load(CHECKER, self.root)
        self.assertEqual(p["buttons"][0]["polygon"][-1], [0, 1])
        self.assertIn("unavailable", p["buttons"][0])
        page = self.root / "private.html"
        preview([p], page)
        data = page.read_text(encoding="ascii")
        vector = (self.folder / "face.svg").read_bytes()
        self.assertIn("data:image/svg+xml;base64," + base64.b64encode(vector).decode("ascii"), data)
        self.assertNotIn(PNG, data)
        self.assertFalse((self.folder / "face.png").exists())
        self.assertNotIn(b"<image", vector)
        self.assertIn(b'points="0,0 1,0 1,1 0,1"', vector)
        self.assertIn("default-src 'none'", data)
        self.assertNotIn("My </script>", data)
        self.assertNotIn('src="preview.js"', data)
        with self.assertRaises(FileExistsError):
            self.convert()

    def test_retrace_copies_only_matching_keys(self):
        with self.assertRaisesRegex(ValueError, "same device"):
            self.convert(PROFILES / "shield-2019" / "profile.jsonc")
        self.labels["shapes"][0]["label"] = "select"
        self.convert(PROFILES / "lg-ai-mr26ga-us" / "profile.jsonc")
        (p,) = load(CHECKER, self.root)
        (key,) = p["buttons"]
        self.assertEqual(key["action"], {"action": "remote.key", "key": "select"})
        self.assertEqual(p["ip"]["protocol"], "lg_webos")
        self.assertEqual(key["ip"], {"command": "ENTER"})
        self.assertEqual(p["ir"]["profile"], "TV/LG/NEC-04")
        self.assertEqual(key["ir"], {"button": "OK"})
        self.assertEqual(key["label"], "Wheel click (OK)")
        self.assertEqual(key["polygon"][-1], [0, 1])

    def test_changed_crop_or_dimensions(self):
        profile = self.convert()
        image = self.folder / "face.svg"
        original = image.read_bytes()
        image.write_bytes(original + b"changed")
        with self.assertRaisesRegex(ValueError, "Image changed"):
            load(CHECKER, self.root)
        image.write_bytes(original)
        profile.write_text(
            profile.read_text(encoding="ascii").replace('"height": 1', '"height": 5'), encoding="ascii"
        )
        with self.assertRaisesRegex(ValueError, "dimensions"):
            load(CHECKER, self.root)

    def test_bad_trace_writes_nothing(self):
        for field, value in (
            ("imageData", "YWJj"),
            ("imageWidth", 2),
            ("imagePath", "wrong.png"),
            ("shapes", self.labels["shapes"] * 2),
        ):
            with self.subTest(field=field):
                old = self.labels[field]
                self.labels[field] = value
                with self.assertRaises(ValueError):
                    self.convert()
                self.assertFalse(self.folder.exists())
                self.labels[field] = old
