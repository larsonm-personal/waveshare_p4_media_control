"""Public fixtures only. No network, database download or hardware."""

import json
import tempfile
import unittest
from contextlib import closing
from pathlib import Path
from unittest.mock import patch

from modules.closet_ir import ir_library, ir_pack, ir_trial
from modules.closet_ir.tests import pack_sample


class PackTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.library, self.journal = pack_sample.populate(self.folder)
        self.output = self.folder / "buttons.local.rs"
        self.send = self.enterContext(patch("modules.closet_ir.cli.send_once"))

    def tearDown(self):
        self.send.assert_not_called()

    def pack(self, *numbers, write=False, home=None):
        args = [*map(str, numbers), "--library", str(self.library), "--journal", str(self.journal)]
        if home is not None:
            layout = self.folder / "config.local.json"
            layout.write_text(json.dumps({"pages": {"home": home}}), encoding="utf-8-sig")
            args += ["--layout", str(layout), "--archive", str(self.folder / "absent.zip")]
        if write:
            args += ["--write", str(self.output)]
        return ir_pack.main(args)

    def test_emitter_export(self):
        path = self.folder / "closet.local.json"
        selected = ir_pack.select([1, 2], self.library, self.journal)
        ir_pack.write_ha(path, selected)
        groups = json.loads(path.read_bytes())
        self.assertEqual(
            groups, {"disc": {"info": selected["disc.info"][1], "back": selected["disc.back"][1]}}
        )
        selected["disc.info"][0]["node"] = "other"
        with self.assertRaises(ValueError):
            ir_pack.write_ha(path, selected)

    def test_emitter_update_survives_interruption_and_replaces_the_whole_set(self):
        path = self.folder / "closet.local.json"
        both = ir_pack.select([1, 2], self.library, self.journal)
        one = ir_pack.select([1], self.library, self.journal)
        ir_pack.write_ha(path, both)
        previous = path.read_bytes()
        for destination, method in ((Path, "replace"), (ir_library.os, "fsync")):
            with (
                self.subTest(method=method),
                patch.object(destination, method, side_effect=OSError("interrupted")),
                self.assertRaises(OSError),
            ):
                ir_pack.write_ha(path, one)
            self.assertEqual(path.read_bytes(), previous)
            self.assertFalse(list(self.folder.glob("*.tmp")))
        ir_pack.write_ha(path, one)
        self.assertEqual(json.loads(path.read_bytes()), {"disc": {"info": one["disc.info"][1]}})

    def test_emitter_is_never_written_over_the_command_library_or_settings(self):
        config = self.folder / "config.local.json"
        config.write_text('{"pages":{"home":{}}}', encoding="ascii")
        for path in (config, self.library):
            with self.subTest(path=path.name):
                original = path.read_bytes()
                with self.assertRaisesRegex(ValueError, "emitter file"):
                    ir_pack.main(
                        [
                            "1",
                            "--library",
                            str(self.library),
                            "--journal",
                            str(self.journal),
                            "--home-assistant",
                            str(path),
                        ]
                    )
                self.assertEqual(path.read_bytes(), original)
        self.assertFalse(list(self.folder.glob("*.tmp")))

    def test_preview_and_selected_export(self):
        before = self.library.read_bytes(), self.journal.read_bytes()
        result = self.pack(2, 1)
        self.assertEqual(result["status"], "preview only")
        self.assertEqual(result["timing_bytes"], 4 * (99 + 67))
        self.assertEqual([item["name"] for item in result["buttons"]], ["disc.back", "disc.info"])
        self.assertNotIn("timings_us", json.dumps(result))
        self.assertFalse(self.output.exists())
        self.assertEqual(self.pack(2, 1, write=True)["use"], "manual only")
        module = self.output.read_text()
        self.assertLess(module.index("disc.back"), module.index("disc.info"))
        self.assertIn("Check aliases", module)
        self.assertIn("abc123", module)
        for label in ("disc.menu", "other.unused", "private-node", "Private test note", "Test player"):
            self.assertNotIn(label, module)
        self.assertEqual(before, (self.library.read_bytes(), self.journal.read_bytes()))
        self.pack(1, write=True)
        self.assertNotIn("disc.back", self.output.read_text())

    def test_home_uses_the_trial_once_for_two_labels_and_ignores_the_idle_gap(self):
        signal = ir_library.lookup("disc.back", self.library)
        signal["timings_us"].append(-6000)
        home = {
            "left": {"label": 'Back "A"', "ir": signal},
            "right": {"label": "Return", "ir": signal},
            "bottom": "scenes",
            "top": {"device": "denon", "action": "compression", "value": "medium", "label": "Quiet"},
        }
        preview = self.pack(3, 2, home=home)
        self.assertEqual(set(preview["home"]), {"left", "right"})
        self.assertEqual(preview["home"]["left"], {"name": "disc.back", "label": 'Back "A"', "trial": 2})
        self.assertEqual(preview["home"]["right"]["trial"], 2)
        self.assertNotIn("timings_us", json.dumps(preview))
        self.assertFalse(self.output.exists())
        self.pack(3, 2, home=home, write=True)
        module = self.output.read_text()
        self.assertEqual(module.count("&BUTTONS[1]"), 2)
        self.assertEqual(module.count("static FRAME_"), 2)
        self.assertIn(r"Back \"A\"", module)
        self.assertNotIn("-6000,", module)
        self.assertNotIn("Quiet", module)
        home["top"]["ir"] = signal
        with self.assertRaisesRegex(ValueError, "Invalid IR button at pages.home.top"):
            self.pack(3, 2, home=home)
        # Exporting without a layout removes previous bindings.
        self.pack(2, write=True)
        self.assertNotIn("&BUTTONS[", self.output.read_text())

    def test_home_rejects_changed_unselected_and_ambiguous_captures(self):
        signal = ir_library.lookup("disc.back", self.library)
        home = {"top": {"label": "Menu", "ir": signal}}
        self.pack(2, home=home, write=True)
        before = self.output.read_bytes()
        for change in ({"carrier_hz": 40000}, {"timings_us": [8001, -70000, 510]}):
            home["top"]["ir"] = {**signal, **change}
            with self.assertRaisesRegex(ValueError, "pages.home.top: no selected trial"):
                self.pack(2, home=home, write=True)
        home["top"]["ir"] = signal
        with self.assertRaisesRegex(ValueError, "no selected trial"):
            self.pack(3, home=home, write=True)
        ir_library.save_signal("disc.duplicate", signal, self.library)
        with closing(ir_trial.journal(self.journal)) as db:
            other = pack_sample.record(db, self.library, "disc.duplicate")
            with self.assertRaisesRegex(ValueError, "one matching trial"):
                self.pack(2, other, home=home, write=True)
            pack_sample.record(db, self.library, "disc.back", "no-response")
            with self.assertRaisesRegex(ValueError, "later"):
                self.pack(2, home=home, write=True)
        self.assertEqual(self.output.read_bytes(), before)

    def test_layout_cannot_overwrite_an_earlier_definition_of_a_position(self):
        layout = self.folder / "config.local.json"
        action = {"label": "Back", "ir": ir_library.lookup("disc.back", self.library)}
        layout.write_text(
            '{"pages":{"home":{"left":"scenes","left":' + json.dumps(action) + "}}}", encoding="utf-8"
        )
        with self.assertRaisesRegex(ValueError, "Duplicate JSON key"):
            ir_pack.main(
                [
                    "2",
                    "--layout",
                    str(layout),
                    "--library",
                    str(self.library),
                    "--journal",
                    str(self.journal),
                    "--write",
                    str(self.output),
                ]
            )
        self.assertFalse(self.output.exists())

    def test_trial_selection(self):
        with self.assertRaisesRegex(ValueError, "one trial"):
            self.pack(1, 1)
        with self.assertRaises(ValueError):
            self.pack(999)
        with closing(ir_trial.journal(self.journal)) as db:
            pack_sample.record(db, self.library, "disc.info", "wrong-effect", mode="Other mode")
            self.pack(1)
            attempt = pack_sample.record(db, self.library, "disc.info", "attempted")
            with self.assertRaises(ValueError):
                self.pack(attempt)
            with self.assertRaisesRegex(ValueError, "later"):
                self.pack(1)
            ir_trial.transition(db, attempt, "attempted", "unsure", "No clear effect")
            with self.assertRaisesRegex(ValueError, "later"):
                self.pack(1)
            success = pack_sample.record(db, self.library, "disc.info")
            self.pack(success)

    def test_claim_order_breaks_ties_even_when_prepared_in_reverse(self):
        with closing(ir_trial.journal(self.journal)) as db:

            def plan():
                return ir_trial.prepare(
                    db,
                    "disc.info",
                    self.library,
                    target="Disc",
                    mode="Info",
                    expect="Overlay",
                    check="Watch TV",
                    node="private-node",
                )["id"]

            first, second, third = plan(), plan(), plan()
            for number in (third, second, first):
                ir_trial.transition(db, number, "prepared", "attempted")
            # Recording outcomes later must not change the attempt order.
            for number, outcome in ((first, "worked"), (second, "wrong-effect"), (third, "worked")):
                ir_trial.transition(db, number, "attempted", outcome, "Checked")
            with db:
                db.execute("UPDATE trials SET attempted_utc = CURRENT_TIMESTAMP")
            with self.assertRaisesRegex(ValueError, "later"):
                self.pack(third)
            self.pack(first)

    def test_legacy_journal_only_upgrades_when_claiming_an_attempt(self):
        with closing(ir_trial.journal(self.journal)) as db:
            pack_sample.record(db, self.library, "disc.info", "wrong-effect")
            with db:
                db.execute("UPDATE trials SET attempted_utc = '2025-01-01 00:00:00'")
                db.execute("ALTER TABLE trials DROP COLUMN attempt_order")
        before = self.journal.read_bytes()
        with self.assertRaisesRegex(ValueError, "tied"):
            self.pack(1)
        self.pack(2)
        self.assertEqual(self.journal.read_bytes(), before)
        with closing(ir_trial.journal(self.journal)) as db:
            success = pack_sample.record(db, self.library, "disc.info")
            self.assertEqual(ir_trial.lookup(db, success)["attempt_order"], 1)
            self.pack(success)

    def test_changed_signal_and_interrupted_write_preserve_pack(self):
        self.pack(2, write=True)
        previous = self.output.read_bytes()
        with (
            patch.object(Path, "replace", side_effect=OSError("write interrupted")),
            self.assertRaises(OSError),
        ):
            self.pack(1, write=True)
        self.assertEqual(self.output.read_bytes(), previous)
        self.assertFalse(list(self.folder.glob("*.tmp")))
        original = self.library.read_text()
        for change in (
            {"carrier_hz": 40000},
            {"timings_us": [8800, -4500, 500]},
            {"origin": {"revision": "new"}},
        ):
            library = json.loads(original)
            library["commands"]["disc.info"].update(change)
            self.library.write_text(json.dumps(library))
            with self.assertRaisesRegex(ValueError, "changed"):
                self.pack(2, 1, write=True)
            self.assertEqual(self.output.read_bytes(), previous)


if __name__ == "__main__":
    unittest.main()
