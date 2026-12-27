"""Revision checks use only temporary libraries and fictional profiles."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from zipfile import ZipFile

from modules.closet_ir import ir_catalog as catalog
from modules.closet_ir import ir_library, ir_review, pronto

PROFILE = "TV/Example/Remote 1"
ON = "0000 006D 0002 0000 0010 0020 0030 0B19"
MENU = "0000 006D 0002 0000 0030 0020 0010 0B19"


class ReviewTests(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        self.library = root / "commands.local.json"
        self.archive = root / "test.zip"

    def save(self, name, key, code=ON, **fields):
        origin = {
            "database": "OpenInfrared",
            "revision": "before",
            "profile": PROFILE,
            "button": key,
            "status": "Unverified",
            "aliases": [],
        }
        origin.update(fields)
        ir_library.save_signal(name, pronto.decode(code), self.library, origin=origin)

    def review(self, keys):
        with ZipFile(self.archive, "w") as db:
            db.writestr("database-after/" + PROFILE + ".json", json.dumps(keys))
        original = self.library.read_bytes()
        with ZipFile(self.archive) as db, patch.object(catalog, "inspect", wraps=catalog.inspect) as decode:
            report = ir_review.review(catalog.Catalog(db, "after"), self.library)
            decode.assert_called_once()
        self.assertEqual(original, self.library.read_bytes())
        self.assertNotIn("timings_us", json.dumps(report))
        return report

    def test_new_alias_without_waveform_change(self):
        self.save("tv.on", "Power ON", secret="never copy me")
        self.save("tv.menu", "Menu", MENU)
        ir_library.save_signal("local.learned", pronto.decode(ON), self.library)
        report = self.review({"Power ON": ON, "POWER TOGGLE": ON, "Menu": MENU.replace("0B19", "0C00")})
        self.assertEqual(report["skipped"], 1)
        self.assertNotIn("local.learned", json.dumps(report))
        self.assertNotIn("never copy me", json.dumps(report))
        on, menu = report["buttons"]  # Changes first, then unchanged.
        self.assertEqual(on["state"], "New alias")
        self.assertEqual(on["added_aliases"], ["POWER TOGGLE"])
        self.assertEqual(on["current_status"], "Check aliases")
        self.assertEqual(on["saved_revision"], "before")
        self.assertEqual(report["revision"], "after")
        self.assertEqual(menu["state"], "Unchanged")

    def test_changed_signal_and_surviving_labels(self):
        self.save("tv.on", "On")
        self.save("tv.menu", "Menu", MENU)
        self.save("tv.old", "On", profile="TV/Example/Removed")
        self.save("tv.broken", "Other")
        report = self.review({"on": ON, "Menu": ON, "Old menu": MENU, "Other": "?"})
        rows = {row["name"]: row for row in report["buttons"]}
        self.assertEqual(rows["tv.on"]["state"], "Key missing")
        self.assertEqual(rows["tv.on"]["old_signal_labels"], ["Menu", "on"])
        self.assertEqual(rows["tv.old"]["state"], "Profile missing")
        self.assertEqual(rows["tv.broken"]["state"], "Unusable key")
        menu = rows["tv.menu"]
        self.assertEqual(menu["state"], "Signal changed")
        self.assertEqual(menu["changes"], ["Timings"])  # Same duration and count, different marks.
        self.assertEqual(menu["old_signal_labels"], ["Old menu"])
        self.assertEqual(menu["added_aliases"], ["on"])

    def test_carrier_and_aliases_are_independent(self):
        self.save("tv.on", "On", aliases=["Power", "Wake"], status="Check aliases")
        saved = ir_library.entry("tv.on", self.library)
        entries = catalog.inspect({"On": ON, "Wake": ON, "Power": ON})
        saved["timings_us"].append(-40000)
        self.assertEqual(ir_review.compare("tv.on", saved, entries)["state"], "Unchanged")
        saved["carrier_hz"] += 1
        self.assertEqual(ir_review.compare("tv.on", saved, entries)["changes"], ["Carrier"])
        row = self.review({"On": ON})["buttons"][0]
        self.assertEqual(row["state"], "Alias removed")
        self.assertEqual(row["removed_aliases"], ["Power", "Wake"])

    def test_warning_change_without_new_aliases(self):
        self.save("tv.on", "On", status="Check frame")
        row = self.review({"On": ON})["buttons"][0]
        self.assertEqual(row["state"], "Warning changed")
        self.assertEqual(row["current_status"], "Unverified")
        self.assertEqual(row["changes"], [])

    def test_bad_or_absent_library_does_not_look_current(self):
        with self.assertRaisesRegex(ValueError, "Missing IR library"):
            ir_review.review(None, self.library)
        self.save("tv.on", "On")
        entry = ir_library.entry("tv.on", self.library)
        entry["carrier_hz"] = 0
        self.assertEqual(ir_review.compare("tv.on", entry, {})["state"], "Invalid saved signal")
        self.save("tv.menu", "Menu", MENU, aliases="Menu")
        with self.assertRaisesRegex(ValueError, "Invalid OpenInfrared origin for tv.menu"):
            self.review({"Menu": MENU})
