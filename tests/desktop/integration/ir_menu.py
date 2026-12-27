"""Run on a synthetic catalog without an archive cache, network or receiver."""

import io
import json
import sys
import unittest
from contextlib import closing, nullcontext
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from desktop.ir import build_ir_menu as menu
from desktop.ir import build_ir_picker, ir_listen, ir_review_menu, ir_trial_menu
from modules.closet_ir import ir_catalog as catalog
from modules.closet_ir import ir_library, ir_trial

FRAME = "0000 006D 0002 0000 0010 0020 0010 0B19"


def row(parent, title):
    return next(child for child in parent["items"] if child["title"] == title)


class FinderTests(unittest.TestCase):
    def test_picker_uses_the_checked_pulses_and_keeps_the_label(self):
        with TemporaryDirectory() as folder, ZipFile(io.BytesIO(), "w") as db:
            output = Path(folder)
            db.writestr("database-fixture/" + "TV/LG/Example.json", json.dumps({"Power": FRAME, "Bad": "?"}))
            db.writestr("database-fixture/" + "LICENSE.txt", "Example notice")
            with patch.object(build_ir_picker, "ROOM", [("TV", "TV/LG", "Example")]):
                self.assertEqual(build_ir_picker.build(catalog.Catalog(db, "fixture"), output), 1)
            data = (output / "TVs/LG/Example.ir").read_text(encoding="utf-8")
            self.assertIn("# OpenInfrared fixture TV/LG/Example", data)
            self.assertIn("name: Power\n", data)
            self.assertNotIn("Bad", data)
            actual = [int(n) for n in data.split("data: ")[1].split()]
            frame = catalog.inspect({"Power": FRAME})["Power"]["signal"]["timings_us"]
            self.assertEqual(actual, list(map(abs, frame)))

    def test_conflicting_alias_and_same_label_in_another_family(self):
        inspect = catalog.inspect
        search = menu.function_menu(
            {
                "TV/Example/First": inspect({"power_on": FRAME, "INPUT BD": FRAME.replace("0020", "0030")}),
                "TV/Example/Second": inspect(
                    {"POWER TOGGLE": FRAME, "power_on": FRAME, "POWER ON": FRAME.replace("0020", "0040")}
                ),
            }
        )
        on_off = row(search, "Power on / off")
        self.assertEqual([k["title"] for k in on_off["items"]], ["POWER ON"])
        unclear = row(search, "Toggle or unclear")
        self.assertEqual(len(unclear["items"]), 2)
        key = row(unclear, "power_on")
        self.assertEqual(key["profile"], "TV/Example/First")
        self.assertEqual(key["button"], "power_on")
        self.assertEqual(key["items"][1]["title"], "Power toggle alias")
        self.assertEqual(row(key, "POWER TOGGLE")["note"], "Same / Second")
        self.assertEqual(row(row(search, "Inputs and presets"), "INPUT BD")["note"], "First")

    def test_prefixes_keep_each_candidate(self):
        rows = [menu.item("INPUT " + ch, str(i)) for ch in "ABC" for i in range(15)]
        groups = menu.prefixes(rows)
        self.assertEqual([g["title"] for g in groups], ["INPUT A...", "INPUT B...", "INPUT C..."])
        self.assertEqual([k for g in groups for k in g["items"]], rows)

    def test_review_keeps_label_changes_private_and_read_only(self):
        with TemporaryDirectory() as folder, ZipFile(io.BytesIO(), "w") as db:
            root = Path(folder)
            library = root / "buttons.local.json"
            archive = root / "example.zip"
            profile = "TV/Example/A"
            db.writestr("database-fixture/" + profile + ".json", json.dumps({"ON": FRAME, "Toggle": FRAME}))
            db.writestr("database-fixture/" + "LICENSE.txt", "Example notice")
            signal = catalog.inspect({"ON": FRAME})["ON"]["signal"]
            ir_library.save_signal("local.learned", signal, library)
            origin = {
                "database": "OpenInfrared",
                "revision": "a" * 40,
                "status": "Unverified",
                "profile": profile,
                "button": "ON",
                "secret": "sensitive",
            }
            ir_library.save_signal("tv.wake", signal, library, origin=origin)
            original = library.read_bytes()
            with patch.object(
                ir_review_menu.catalog_cli, "pinned", return_value=nullcontext(catalog.Catalog(db, "fixture"))
            ):
                output = ir_review_menu.generate(archive, library, root)
            data = output.read_text(encoding="utf-8")
            review = json.loads(data)
            self.assertEqual(review["revision"], "fixture")
            wake = row(review, "tv.wake")
            self.assertEqual(row(wake, "New alias")["note"], "Toggle")
            self.assertEqual(len(row(wake, "Saved revision")["items"]), 2)
            self.assertEqual(row(review, "Other sources")["note"], "1 skipped")
            for private in ("local.learned", "timings_us", "sensitive"):
                self.assertNotIn(private, data)
            self.assertEqual(original, library.read_bytes())
            with self.assertRaisesRegex(ValueError, "separate folder"):
                ir_review_menu.generate(archive, output, root)
            with patch.object(ir_library, "load", side_effect=AssertionError("private library")):
                demo = ir_review_menu.examples()
            self.assertEqual(row(demo, "demo.info")["note"], "Key missing")
            self.assertNotIn("tv.wake", json.dumps(demo))

    def test_private_trial_snapshot_keeps_warnings_and_omits_the_frame(self):
        folder = self.enterContext(TemporaryDirectory())
        root = Path(folder)
        journal = root / "trials.local.sqlite3"
        library = root / "commands.local.json"
        origin = {
            "button": "INFO",
            "profile": "DVD/Example/R1",
            "aliases": ["DISPLAY"],
            "status": "Check aliases",
            "revision": "test",
        }
        ir_library.save_signal(
            "disc.info", {"carrier_hz": 38000, "timings_us": [9000, -4500, 560]}, library, origin=origin
        )
        with closing(ir_trial.journal(journal)) as db:
            ir_trial.prepare(
                db,
                "disc.info",
                library,
                target="Desk player",
                mode="Remote 1",
                expect="Info appears",
                check="Watch the TV",
                node="private-node",
            )
            ir_trial.transition(db, 1, "prepared", "attempted")
            ir_trial.transition(db, 1, "attempted", "wrong-effect", "Setup opened instead of Info")
        original = journal.read_bytes()
        library.unlink()  # Review needs only the journal.
        output = ir_trial_menu.write_menu(journal, root / "preview")
        saved = output.read_text(encoding="utf-8")
        self.assertNotIn("private-node", saved)
        self.assertNotIn("timings_us", saved)
        self.assertEqual(journal.read_bytes(), original)
        page = json.loads(saved)
        self.assertEqual(page["source"], "IR trials")
        trial = row(page, "1. Info")
        self.assertEqual(row(trial, "Wrong effect")["note"], "Setup opened instead of Info")
        self.assertEqual(len(row(trial, "Wrong effect")["items"]), 2)
        details = row(trial, "Button details")
        self.assertEqual(row(details, "Same waveform")["note"], "DISPLAY")
        self.assertEqual(row(details, "Catalog warning")["note"], "Check aliases")
        self.assertNotIn("Desk player", json.dumps(ir_trial_menu.examples()))

    def test_directory_offsets_use_utf8_bytes_and_brand_scope(self):
        stream = io.BytesIO()
        with ZipFile(io.BytesIO(), "w") as db:
            for name, code in [
                ("DVD/Able/Remot\xe9", FRAME),
                ("TV/Able/Same", FRAME),
                ("TV/Box/Same", "malformed"),
            ]:
                db.writestr("database-fixture/" + name + ".json", json.dumps({"Menu": code}))
            index = menu.directory(catalog.Catalog(db, "fixture"), stream)

        def page(brand):
            link = row(row(row(index, "TV"), brand[0]), brand)
            stream.seek(link["offset"])
            return json.loads(stream.readline())

        remote = row(page("Able"), "Same")
        key = row(row(remote, "Info and menus"), "Menu")
        self.assertEqual(key["profile"], "TV/Able/Same")
        self.assertNotIn("items", row(page("Box"), "Same"))
        self.assertNotIn(b"timings_us", stream.getvalue())
        self.assertNotIn(FRAME.encode(), stream.getvalue())


class ListenerTests(unittest.IsolatedAsyncioTestCase):
    async def test_repeat_noise_and_reboot_between_index_and_frame(self):
        class Receiver:
            async def call(self, name, **args):
                assert (name, args) == ("since", {"after_id": 0})
                return {"boot": 42, "items": [{"id": n} for n in range(1, 13)]}

            async def frame(self, index):
                if index == 10:
                    return {"error": "expired"}
                return {
                    "boot": 43 if index == 12 else 42,
                    "id": index,
                    "length": 3,
                    "timings_us": [450, 500 if index == 11 else -500, 550],
                }

        presses = {}
        self.assertEqual(await ir_listen.collect(Receiver(), 42, 0, presses), 12)
        self.assertEqual(list(presses), [f"Press {i}" for i in range(2, 10)])
        self.assertTrue(all(p == {"timings_us": [450, -500, 550]} for p in presses.values()))

    async def test_only_fresh_complete_presses_reach_the_mailbox(self):
        class Receiver:
            async def call(self, name, **args):
                assert (name, args) == ("since", {"after_id": 10})
                return {"boot": 42, "items": [{"id": 11}, {"id": 12}]}

            async def frame(self, index):
                return {
                    "boot": 42,
                    "id": index,
                    "length": 3 if index == 12 else 4,
                    "timings_us": [450, -500, 550],
                }

        with TemporaryDirectory() as folder:
            path = Path(folder) / "recent.local.json"
            presses = {}
            self.assertEqual(await ir_listen.collect(Receiver(), 42, 10, presses), 12)
            ir_listen.publish(path, presses)
            self.assertEqual(ir_library.load(path), {"Press 12": {"timings_us": [450, -500, 550]}})
            with self.assertRaises(RuntimeError):
                await ir_listen.collect(Receiver(), 41, 10, presses)


if __name__ == "__main__":
    unittest.main()
