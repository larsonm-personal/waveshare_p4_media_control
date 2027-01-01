"""Four short synthetic presses and a local stand-in for the checked archive."""

import io
import json
import unittest
from contextlib import nullcontext
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from zipfile import ZipFile

from modules.closet_ir import ir_catalog
from tools import ir_compare

PROFILE = "AV Receiver/Denon/DNK-example"
NAMES = ["sample.first", "sample.second", "sample.third", "sample.fourth"]


class ComparisonTests(unittest.TestCase):
    def setUp(self):
        self.library = Path(self.enterContext(TemporaryDirectory())) / "commands.local.json"
        archive = self.enterContext(ZipFile(io.BytesIO(), "w"))
        db = ir_catalog.Catalog(archive, "fictional")
        first = "0000 006D 002E 0000 0080 0040 " + "0010 0010 " * 44 + "0010 0500"
        second = first.replace("0010 0010", "0010 0030", 1)
        keys = {"Info": first, "Display": first, "Back": second, "Bad": "invalid"}
        for path in (PROFILE, "Other/Example/Tie"):
            archive.writestr(db.root + path + ".json", json.dumps(keys))
        self.enterContext(patch.object(ir_compare.catalog_cli, "pinned", return_value=nullcontext(db)))
        signals = db.entries(PROFILE)
        self.commands = {}
        for index, name in enumerate(NAMES):
            t = signals["Info" if index < 2 else "Back"]["signal"]["timings_us"]
            offset = -4 if index % 2 else 4
            self.commands[name] = {"timings_us": [v + offset for v in t] + [-60000], "carrier_hz": 43000}

    def compare(self, *args):
        original = json.dumps({"version": 1, "commands": self.commands}).encode()
        self.library.write_bytes(original)
        result = ir_compare.main(
            [*NAMES, "--library", str(self.library), "--reference", PROFILE, "Info", "Back", *args]
        )
        self.assertEqual(self.library.read_bytes(), original)
        self.assertNotIn("timings_us", json.dumps(result))
        self.assertNotIn(NAMES[0], json.dumps(result))
        return result

    def test_aliases_ties_and_carrier_assumptions(self):
        result = self.compare("--reference", PROFILE, "Bad", "Missing")
        self.assertEqual(result["search"]["best_count"], 2)
        self.assertEqual(result["search"]["buttons"][0]["spread_us"], 8)
        reference, missing = result["references"]
        self.assertEqual(reference["A"]["max_error_us"], [4, 4])
        self.assertEqual(reference["A"]["aliases"], ["Display"])
        self.assertEqual(reference["A"]["status"], "Check 44-bit frame")
        self.assertEqual(reference["B"]["interior_pairs"], 44)
        self.assertEqual(missing["A"]["status"], "Unusable key")
        self.assertEqual(missing["B"]["status"], "Key missing")
        press = result["presses"]["A1"]
        self.assertEqual(press["assumed_carrier_hz"], 43000)
        self.assertNotEqual(reference["A"]["carrier_hz"], 43000)
        self.assertEqual(press["first_frame"]["first_mark_us"], reference["A"]["first_mark_us"] + 4)

    def test_longer_frames_are_never_padded_or_scored(self):
        for name in NAMES[:2]:
            self.commands[name]["timings_us"][-1:-1] = [-400, 400] * 4
        result = self.compare()
        self.assertEqual(result["search"]["status"], "No match")
        self.assertEqual(result["presses"]["A2"]["first_frame"]["interior_pairs"], 48)
        info = result["references"][0]["A"]
        self.assertEqual(info["length_delta"], [8, 8])
        self.assertEqual(info["max_error_us"], [None, None])

    def test_gaps_only_split_on_request(self):
        self.commands[NAMES[1]]["timings_us"][-1:-1] = [-22000, 500, -400, 500]
        before = self.compare()
        self.assertEqual(before["search"]["status"], "Repeat lengths differ")
        self.assertEqual(before["references"][0]["A"]["max_error_us"], [4, None])
        after = self.compare("--gap-us", "22000", "--contains", "Other")
        self.assertEqual(after["presses"]["A2"]["gaps_us"], [22000])
        self.assertEqual(after["search"]["buttons"][0]["frame_lengths"], [[91], [91, 3]])
        self.assertEqual(after["references"][0]["A"]["max_error_us"], [4, 4])

        tail = after["presses"]["A2"]["later_frames"]
        self.assertEqual(tail[0]["status"], "Different length")
        self.assertIsNone(tail[0]["max_error_us"])

    def test_later_frames_expose_a_second_key_without_changing_the_first_frame_match(self):
        press = self.commands[NAMES[0]]["timings_us"]
        same = self.commands[NAMES[1]]["timings_us"][:-1]
        other = self.commands[NAMES[2]]["timings_us"][:-1]
        press[-1:] = [-25000, *same, -26500, *other, -65000]
        report = self.compare("--gap-us", "20000")
        row = report["presses"]["A1"]
        self.assertEqual(row["gaps_us"], [25000, 26500])
        one, two = row["later_frames"]
        self.assertEqual(one["status"], "Within tolerance")
        self.assertEqual(one["max_error_us"], 8)
        self.assertEqual(two["status"], "Different timings")
        self.assertEqual(two["interior_pairs"], 44)
        self.assertEqual(report["references"][0]["A"]["max_error_us"], [4, 4])
        self.assertNotIn("timings_us", json.dumps(report))

    def test_a_repeat_renamed_in_the_library_is_not_independent_evidence(self):
        metadata = {"boot": 879012, "id": 17, "similar": False}
        self.commands[NAMES[0]]["capture"] = metadata
        self.commands[NAMES[1]]["capture"] = metadata.copy()
        with self.assertRaisesRegex(ValueError, "same capture"):
            self.compare()
        self.commands[NAMES[1]]["capture"]["id"] = 18
        report = self.compare()
        self.assertEqual(report["search"]["capture_ids_checked"], 2)
        self.assertNotIn("879012", json.dumps(report))
        self.commands[NAMES[1]]["capture"]["similar"] = True
        with self.assertRaisesRegex(ValueError, "repeat"):
            self.compare()

    def test_imported_and_reused_entries_are_refused(self):
        self.commands[NAMES[0]]["origin"] = {"database": "Example"}
        with self.assertRaisesRegex(ValueError, "learned"):
            self.compare()
        with self.assertRaisesRegex(ValueError, "distinct"):
            ir_compare.main(
                [*NAMES[:3], NAMES[0], "--library", str(self.library), "--reference", PROFILE, "A", "B"]
            )
