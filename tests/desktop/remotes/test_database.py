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
from desktop.remotes.catalog import PROFILES, load, preview
from desktop.remotes.trace import trace

CHECKER = Path(os.environ["PUCK_REMOTE_CHECKER"])
PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="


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
                art = ET.parse(PROFILES / name / "face.svg")
                painted = {
                    elem.attrib["id"]: elem.attrib["points"]
                    for elem in art.iter("{http://www.w3.org/2000/svg}polygon")
                }
                regions = {
                    "key-" + b["id"]: " ".join(f"{x},{y}" for x, y in b["polygon"]) for b in p["buttons"]
                }
                self.assertEqual(painted, regions)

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
                svg = (PROFILES / name / "face.svg").read_bytes()
                hidden = shortcuts.get(name, set())
                original = {key["id"]: key for key in profile["buttons"]}
                layout, data = prepare_artwork(profile, svg, hide_app_buttons=True)
                self.assertEqual({key["id"] for key in layout["buttons"]}, original.keys() - hidden)
                art = check_image(layout["image"], data)
                self.assertEqual(
                    {node.get("id") for node in art.findall(".//{*}polygon")},
                    {"key-" + key for key in original.keys() - hidden},
                )
                labels = {"".join(node.itertext()).casefold() for node in art.findall(".//{*}text")}
                for key in hidden:
                    self.assertNotIn(original[key]["label"].casefold(), labels)
                self.assertEqual(data == svg, not hidden)
                self.assertEqual(prepare_artwork(profile, svg, hide_app_buttons=False), (profile, svg))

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
