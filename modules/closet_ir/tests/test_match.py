"""Offline button identification on synthetic waves and a tiny in-memory catalog."""

import io
import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

from modules.closet_ir import ir_catalog as catalog
from modules.closet_ir import ir_match as match
from modules.closet_ir import pronto

A = "0000 006D 0003 0000 0010 0020 0010 0020 0010 0B19"
B = A.replace("0020", "0040", 1)
C = B.replace("0040", "0041")


def presses(code, jitter=6):
    timings = pronto.decode(code)["timings_us"]
    return [
        {"carrier_hz": 45000, "timings_us": [t + offset for t in timings] + [-65000]}
        for offset in (-jitter, jitter)
    ]


class MatchTests(unittest.TestCase):
    def setUp(self):
        archive = self.enterContext(ZipFile(io.BytesIO(), "w"))
        self.db = catalog.Catalog(archive, "synthetic")
        for family, buttons in {
            "Alpha": {"Power": A, "Toggle": A, "Back": B, "Bad": "garbage"},
            "Beta": {"On": A, "Exit": B},
            "Gamma": {"On": A, "Exit": C},
            "Solo": {"Back": B},
        }.items():
            archive.writestr("database-synthetic/TV/Example/" + family + ".json", json.dumps(buttons))
        self.samples = presses(A) + presses(B)

    def test_two_keys_rank_families_and_preserve_ties(self):
        report = match.search(self.db, self.samples, tolerance_us=40)
        self.assertEqual(report["revision"], "synthetic")
        self.assertEqual(report["status"], "Tied families")
        self.assertEqual(report["best_count"], 2)
        self.assertEqual([m["profile"].split("/")[-1] for m in report["matches"]], ["Alpha", "Beta", "Gamma"])
        self.assertEqual(report["matches"][0]["buttons"][0], {"error_us": 6, "labels": [["Power", "Toggle"]]})
        self.assertGreater(report["matches"][2]["worst_us"], 6)
        self.assertEqual(report["buttons"][0]["spread_us"], 12)
        self.assertEqual(report["buttons"][0]["frame_lengths"], [[5], [5]])

    def test_shared_key_noise_and_disagreement(self):
        report = match.search(self.db, presses(A) + presses(C))
        self.assertEqual([m["profile"] for m in report["matches"]], ["TV/Example/Gamma"])
        self.assertEqual(match.search(self.db, presses(A) * 2)["status"], "Keys too similar")
        self.assertEqual(match.search(self.db, self.samples, tolerance_us=2)["status"], "Repeats disagree")
        self.assertEqual(match.search(self.db, self.samples, contains="missing")["status"], "No profiles")
        for sample in self.samples[2:]:
            sample["timings_us"][2] += 200
        result = match.search(self.db, self.samples)
        self.assertEqual(result["status"], "No match")
        self.assertEqual([b["profiles"] for b in result["buttons"]], [3, 0])

    def test_repeat_gap_is_explicit(self):
        self.samples[0]["timings_us"][-1:] = [-20000, 400, -450, 400, -65000]
        self.assertEqual(match.search(self.db, self.samples)["status"], "Repeat lengths differ")
        report = match.search(self.db, self.samples, gap_us=18000, contains="ALPHA")
        self.assertEqual(report["status"], "Candidate only")
        self.assertEqual(report["buttons"][0]["frame_lengths"], [[5, 3], [5]])
        self.assertEqual(report["buttons"][0]["longest_space_us"][0], 20000)
        with self.assertRaisesRegex(ValueError, "Gap splits"):
            match.search(self.db, self.samples, gap_us=1)

    def test_a_capture_saved_under_another_name_is_still_one_press(self):
        from modules.closet_ir import ir_library

        library = Path(self.enterContext(TemporaryDirectory())) / "commands.local.json"
        names = ["tv.a1", "tv.a2", "tv.b1", "tv.b2"]

        def save(name, signal, boot, seq, similar=False):
            frame = dict(signal, boot=boot, id=seq, similar=similar, length=len(signal["timings_us"]))
            ir_library.save(name, boot, seq, frame, 38000, library)

        for name, signal, seq in zip(names, self.samples, [1, 2, 3, 4], strict=True):
            save(name, signal, 91038, seq)
        save("tv.again", self.samples[0], 91038, 1)
        save("tv.repeat", self.samples[1], 91038, 5, similar=True)
        save("tv.cold", self.samples[1], 91039, 1)
        original = library.read_bytes()
        args = match.parser().parse_args([*names, "--library", str(library)])
        args.captures[1] = "tv.again"
        with self.assertRaisesRegex(ValueError, "same capture"):
            match.run(self.db, args)
        args.captures[1] = "tv.repeat"
        with self.assertRaisesRegex(ValueError, "repeat"):
            match.run(self.db, args)
        args.captures[1] = "tv.cold"
        report = match.run(self.db, args)
        self.assertEqual(report["capture_ids_checked"], 4)
        self.assertEqual(report["status"], "Tied families")
        self.assertNotIn("91038", json.dumps(report))
        self.assertNotIn("tv.cold", json.dumps(report))
        self.assertEqual(library.read_bytes(), original)

    def test_saved_presses_are_read_only(self):
        with TemporaryDirectory() as folder:
            library = Path(folder) / "commands.local.json"
            names = ["tv.a1", "tv.a2", "tv.b1", "tv.b2"]
            data = dict(zip(names, self.samples, strict=True))
            library.write_text(json.dumps({"version": 1, "commands": data}))
            original = library.read_bytes()
            args = match.parser().parse_args([*names, "--library", str(library)])
            report = match.run(self.db, args)
            self.assertEqual(report["capture_ids_checked"], 0)
            self.assertEqual(library.read_bytes(), original)
            self.assertNotIn("timings_us", json.dumps(report))
            self.assertNotIn("tv.a1", json.dumps(report))
            data["tv.a1"]["origin"] = {"database": "OpenInfrared"}
            library.write_text(json.dumps({"version": 1, "commands": data}))
            with self.assertRaisesRegex(ValueError, "catalog import"):
                match.run(self.db, args)
            args.captures[0] = "tv.a2"
            with self.assertRaisesRegex(ValueError, "separately"):
                match.run(self.db, args)


if __name__ == "__main__":
    unittest.main()
