"""Exercise the local journal with fake frames and no ESPHome connection."""

import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

from modules.closet_ir import ir_library, ir_trial


class TrialTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.library = Path(folder.name) / "commands.local.json"
        self.db = Path(folder.name) / "trials.local.sqlite3"
        self.signal = {"carrier_hz": 38000, "timings_us": [9000, -4500, 560]}
        self.origin = {
            "profile": "DVD/Example/R1",
            "button": "INFO",
            "revision": "abc",
            "status": "Check aliases",
            "aliases": ["DISPLAY"],
        }
        ir_library.save_signal("disc.info", self.signal, self.library, origin=self.origin)
        self.send = self.enterContext(patch("modules.closet_ir.cli.send_once"))
        self.enterContext(redirect_stdout(io.StringIO()))

    def run_cli(self, *args):
        return ir_trial.main(["--library", str(self.library), "--journal", str(self.db), *args])

    def plan(self):
        return self.run_cli(
            "prepare",
            "disc.info",
            "--target",
            "Disc player",
            "--mode",
            "Remote 1",
            "--expect",
            "Info appears",
            "--check",
            "Watch TV",
            "--expected-name",
            "closet",
        )

    def test_preview_cancel_and_reopen(self):
        self.assertEqual(self.run_cli("list"), [])
        self.assertFalse(self.db.exists())
        proposal = self.plan()
        self.assertEqual(proposal["command"]["origin"], self.origin)
        self.assertNotIn("timings_us", json.dumps(proposal))
        self.assertEqual(self.run_cli("test", "1")["status"], "preview only")
        with self.assertRaises(ValueError):
            self.run_cli("record", "1", "worked", "Too early")
        self.run_cli("cancel", "1")
        with self.assertRaises(ValueError):
            self.run_cli("test", "1", "--transmit")
        self.assertEqual(self.run_cli("list")[0]["state"], "cancelled")
        self.send.assert_not_called()

    def test_changes_to_signal_or_origin_block_the_attempt(self):
        self.plan()
        data = json.loads(self.library.read_text())
        for change in (
            {"carrier_hz": 40000},
            {"timings_us": [9010, -4500, 560]},
            {"origin": {**self.origin, "button": "BACK"}},
        ):
            data["commands"]["disc.info"] = {**self.signal, "origin": self.origin, **change}
            self.library.write_text(json.dumps(data))
            with self.assertRaisesRegex(ValueError, "changed"):
                self.run_cli("test", "1", "--transmit")
        self.send.assert_not_called()

    def test_attempt_committed_before_timeout(self):
        self.plan()

        async def missing_reply(*_args):
            # A second connection sees the claim even while the first call is pending.
            self.assertEqual(ir_trial.history(self.db)[0]["state"], "attempted")
            with self.assertRaises(ValueError):
                self.run_cli("cancel", "1")
            raise TimeoutError()

        self.send.side_effect = missing_reply
        with self.assertRaises(TimeoutError):
            self.run_cli("test", "1", "--transmit")
        with self.assertRaises(ValueError):
            self.run_cli("test", "1", "--transmit")
        self.send.assert_awaited_once_with(self.signal, None, "closet")
        self.assertEqual(self.run_cli("record", "1", "unsure", "Display asleep")["state"], "unsure")

    def test_outcomes_are_per_attempt_and_preserve_the_library(self):
        original = self.library.read_bytes()
        for outcome in ir_trial.OUTCOMES:
            number = str(self.plan()["id"])
            result = self.run_cli("test", number, "--transmit")
            self.assertEqual(result["state"], "attempted")
            self.assertIsNone(result["observation"])
            self.run_cli("record", number, outcome, "Checked on screen")
            with self.assertRaises(ValueError):
                self.run_cli("test", number, "--transmit")
        self.assertEqual(self.send.await_count, 4)
        self.assertEqual(self.library.read_bytes(), original)
        self.library.unlink()
        self.assertEqual([row["state"] for row in self.run_cli("list")], list(reversed(ir_trial.OUTCOMES)))
