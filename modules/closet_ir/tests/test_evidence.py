"""Exercise the trial comparison with disposable observations and no network."""

import json
import tempfile
import unittest
from contextlib import closing
from pathlib import Path
from unittest.mock import patch

from modules.closet_ir import ir_library, ir_pack, ir_trial


class Evidence(unittest.TestCase):
    def setUp(self):
        tmp = self.enterContext(tempfile.TemporaryDirectory())
        self.db = Path(tmp) / "trials.local.sqlite3"
        self.library = Path(tmp) / "commands.local.json"
        self.wave = {"carrier_hz": 38000, "timings_us": [550, -900, 550]}
        for name in ("demo.command", "demo.alias"):
            ir_library.save_signal(name, self.wave, self.library)
        self.sender = self.enterContext(patch("modules.closet_ir.cli.send_once"))
        self.addCleanup(self.sender.assert_not_called)

    def cli(self, *args):
        return ir_trial.main(["--library", str(self.library), "--journal", str(self.db), *map(str, args)])

    def attempt(self, name="demo.command", target="AVR", mode="1", node="closet"):
        with closing(ir_trial.journal(self.db)) as db:
            n = ir_trial.prepare(
                db,
                name,
                self.library,
                target=target,
                mode=mode,
                expect="fixed setting",
                check="front panel",
                node=node,
            )["id"]
            ir_trial.transition(db, n, "prepared", "attempted")
            return n

    def power(self, start, goal="on", **kwargs):
        n = self.attempt(**kwargs)
        self.cli(
            "record",
            n,
            "worked",
            "Observed at receiver",
            "--avr",
            goal,
            "--before",
            start,
            "--after",
            goal,
            "--doors-closed",
            "--outlets-off",
        )
        return n

    def input(self, start, goal):
        n = self.attempt()
        self.cli(
            "record",
            n,
            "worked",
            "Checked source",
            "--avr",
            "input",
            "--input",
            goal,
            "--before",
            start,
            "--after",
            goal,
            "--doors-closed",
        )
        return n

    def status(self, expected, *numbers):
        result = self.cli("assess", *numbers)
        self.assertEqual(result["status"], expected, result)
        self.assertFalse(result["automatic"])
        self.assertNotIn("timings", json.dumps(result))

    def test_offline_pair_and_no_writes(self):
        with self.assertRaises(ValueError):
            self.cli("assess", 1)
        self.assertFalse(self.db.exists())
        a = self.power("standby")
        b = self.power("on")
        saved = (self.db.read_bytes(), self.library.read_bytes())
        self.status("manual-only", a)
        self.status("observed-pair", b, a)
        review = self.cli("assess", b, a)
        self.assertEqual([r["before"] for r in review["readings"]], ["on", "standby"])
        self.assertTrue(all(r["outlets_off"] for r in review["readings"]))
        self.assertEqual(saved, (self.db.read_bytes(), self.library.read_bytes()))
        with self.assertRaises(ValueError):
            self.cli("assess", a, a)

    def test_standby_needs_both_states(self):
        a = self.power("on", "standby")
        b = self.power("on", "standby")
        self.status("manual-only", a, b)
        c = self.power("standby", "standby")
        self.status("observed-pair", b, c)

    def test_unresolved_attempt_and_alias_invalidate_older_results(self):
        a = self.power("standby")
        b = self.power("on")
        failed = self.attempt("demo.alias")
        self.status("unverified", a, b)
        with self.assertRaisesRegex(ValueError, "later"):
            ir_pack.select([a], self.library, self.db)
        self.cli("record", failed, "wrong-effect", "Different source")
        fresh = self.power("on")
        self.status("unverified", a, fresh)
        self.status("observed-pair", fresh, self.power("standby"))
        self.assertIn("demo.command", ir_pack.select([fresh], self.library, self.db))

    def test_never_combine_setups_or_command_names(self):
        a = self.power("standby")
        for change in [{"target": "Other"}, {"mode": "2"}, {"node": "side"}, {"name": "demo.alias"}]:
            self.status("unverified", a, self.power("on", **change))

    def test_distinct_frame_or_another_room_does_not_invalidate_pair(self):
        a, b = self.power("on"), self.power("standby")
        ir_library.save_signal("demo.other", {**self.wave, "carrier_hz": 40000}, self.library)
        self.attempt("demo.other")
        self.attempt("demo.alias", node="second")
        self.status("observed-pair", a, b)
        self.assertIn("demo.command", ir_pack.select([a], self.library, self.db))

    def test_unconfirmed_or_expired_plans_are_not_sends(self):
        a, b = self.power("on"), self.power("standby")
        with closing(ir_trial.journal(self.db)) as db:
            trial = ir_trial.prepare(
                db,
                "demo.alias",
                self.library,
                target="AVR",
                mode="1",
                expect="Display",
                check="Observe",
                node="closet",
            )
        self.status("observed-pair", a, b)
        self.cli("cancel", trial["id"])
        self.status("observed-pair", a, b)

    def test_ordinary_observations_do_not_count_as_discrete_proof(self):
        a = self.attempt()
        self.cli("record", a, "worked", "Info appeared")
        self.status("manual-only", a, self.power("on"))
        self.status("unverified", a, self.attempt())

    def test_missing_power_guard_and_wrong_goal_do_not_consume_observation(self):
        n = self.attempt()
        opts = ["--avr", "on", "--before", "standby", "--after", "on"]
        for bad in [
            opts,
            [*opts, "--doors-closed"],
            [*opts[:-1], "standby", "--outlets-off", "--doors-closed"],
            ["--outlets-off"],
        ]:
            with self.assertRaises(ValueError):
                self.cli("record", n, "worked", "Power", *bad)
        with self.assertRaises(ValueError):
            self.cli("record", n, "unsure", "Power", *opts, "--outlets-off", "--doors-closed")
        self.assertEqual(self.cli("list")[0]["state"], "attempted")
        self.cli("record", n, "unsure", "Could not verify")
        self.status("unverified", n)

    def test_input_selection_and_changed_source_or_frame(self):
        a, b = self.input("BD", "BD"), self.input("MPLAY", "BD")
        self.status("observed-pair", a, b)
        self.status("manual-only", a, self.input("bd", "BD"))
        other = self.input("BD", "MPLAY")
        self.status("unverified", a, b)
        self.status("unverified", a, other)
        c = self.input("MPLAY", "MPLAY")
        self.status("observed-pair", c, other)
        data = json.loads(self.library.read_bytes())
        data["commands"]["demo.command"]["carrier_hz"] = 36000
        self.library.write_text(json.dumps(data))
        self.status("unverified", c, other)

    def test_unknown_input_and_changed_target_are_not_observations(self):
        n = self.attempt()
        for start, after in [("unknown", "BD"), ("  BD", "BD"), ("MPLAY", "NET")]:
            with self.assertRaises(ValueError):
                self.cli(
                    "record",
                    n,
                    "worked",
                    "Source change",
                    "--avr",
                    "input",
                    "--input",
                    "BD",
                    "--before",
                    start,
                    "--after",
                    after,
                    "--doors-closed",
                )
        self.status("unverified", n)
