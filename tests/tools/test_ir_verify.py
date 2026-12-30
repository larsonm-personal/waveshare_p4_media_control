"""Only fictional trials, temporary exports and reference profiles."""

import json
import os
import unittest
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory

from modules.closet_ir import ir_library, ir_pack, ir_trial
from modules.closet_ir.tests import pack_sample
from tools import ir_verify

CHECKER = Path(os.environ.get("PUCK_REMOTE_CHECKER", ir_verify.CHECKER))


class ExportTests(unittest.TestCase):
    def setUp(self):
        self.folder = Path(self.enterContext(TemporaryDirectory()))
        self.library, self.journal = pack_sample.populate(self.folder)
        self.module = self.folder / "manual.local.rs"
        self.emitter = self.folder / "emitter.local.json"
        self.args = ["1", "2", "--library", str(self.library), "--journal", str(self.journal)]
        ir_pack.main([*self.args, "--home-assistant", str(self.emitter)])

    def verify(self, *extra):
        return ir_verify.main([*self.args, "--home-assistant", str(self.emitter), *extra])

    def test_exact_module_with_bindings_and_no_private_evidence_in_report(self):
        layout = self.folder / "wheel.local.json"
        back = {"label": "Back", "ir": ir_library.lookup("disc.back", self.library)}
        layout.write_text(json.dumps({"pages": {"home": {"top": back}}}), encoding="ascii")
        args = [*self.args, "--layout", str(layout)]
        ir_pack.main([*args, "--write", str(self.module)])
        files = (self.library, self.journal, self.module, layout, self.emitter)
        before = [p.read_bytes() for p in files]
        result = ir_verify.main([*args, "--module", str(self.module)])
        self.assertEqual(result["bindings"]["top"]["trial"], 2)
        for report in (result, self.verify()):
            self.assertEqual(report["buttons"][0]["source"]["status"], "Check aliases")
            for private in ("timings_us", "private-node", "Private test note", "Test player"):
                self.assertNotIn(private, json.dumps(report))
        with self.assertRaisesRegex(ValueError, "Module differs"):
            ir_verify.main([*self.args, "--module", str(self.module)])
        self.assertEqual(before, [p.read_bytes() for p in files])
        self.module.write_bytes(before[2][:-1])
        with self.assertRaisesRegex(ValueError, "Module differs"):
            ir_verify.main([*args, "--module", str(self.module)])

    def test_later_failed_trial_or_changed_signal_blocks_an_old_export(self):
        before = self.emitter.read_bytes()
        with closing(ir_trial.journal(self.journal)) as db:
            pack_sample.record(db, self.library, "disc.back", "wrong-effect")
        with self.assertRaisesRegex(ValueError, "later"):
            self.verify()
        data = json.loads(self.library.read_bytes())
        data["commands"]["disc.info"]["carrier_hz"] = 41500
        self.library.write_text(json.dumps(data), encoding="ascii")
        with self.assertRaisesRegex(ValueError, "changed"):
            self.verify()
        self.assertEqual(self.emitter.read_bytes(), before)

    def test_extra_duplicate_changed_or_missing_exported_commands(self):
        before = json.loads(self.emitter.read_bytes())
        keys = before["disc"]
        for changed in (
            {**keys, "other": keys["info"]},
            {"info": keys["info"]},
            {**keys, "back": keys["info"]},
            {**keys, "back": {**keys["back"], "carrier_hz": 39000.0}},
        ):
            self.emitter.write_text(json.dumps({"disc": changed}), encoding="ascii")
            with self.assertRaises(ValueError):
                self.verify()
        self.emitter.write_text('{"disc": {}, "disc": ' + json.dumps(keys) + "}", encoding="ascii")
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            self.verify()

    @unittest.skipUnless(CHECKER.is_file(), "Build puck_remote_check for JSONC and profile checks")
    def test_only_named_emitter_and_active_modes_with_case_sensitive_commands(self):
        room = self.folder / "room.jsonc"
        emitter = "infrared.sample"
        disc = {
            "profile": "panasonic-n2qayb001206",
            "revision": 1,
            "mode": "ir_only",
            "ir": {"destination": emitter, "device": "disc", "commands": {"back": "back", "status": "info"}},
        }
        tv = {
            "profile": "lg-ai-mr26ga-us",
            "revision": 1,
            "mode": "ip_first",
            "ir": {"destination": "infrared.other", "device": "tv", "commands": {"home": "Home"}},
        }

        def check():
            text = "// Sample only\n" + json.dumps({"remotes": {"disc": disc, "tv": tv}})
            room.write_text(text, encoding="ascii")
            return self.verify("--room", str(room), "--emitter", emitter, "--checker", str(CHECKER))

        expected = {"disc.back": "disc.back", "disc.status": "disc.info"}
        self.assertEqual(check()["bindings"], expected)
        tv["ir"]["destination"] = emitter
        with self.assertRaisesRegex(ValueError, "tv.home"):
            check()
        tv["mode"] = "ip_only"
        self.assertEqual(check()["bindings"], expected)
        disc["mode"] = "ip_only"
        with self.assertRaisesRegex(ValueError, "No IR assignments"):
            check()
        disc["mode"] = "ip_first"
        disc["ir"]["commands"]["back"] = "Back"
        with self.assertRaisesRegex(ValueError, "disc.back"):
            check()
        disc["ir"]["commands"] = {"typo": "back"}
        with self.assertRaisesRegex(ValueError, "Unknown button typo on panasonic-n2qayb001206"):
            check()

    @unittest.skipUnless(CHECKER.is_file(), "Build puck_remote_check for JSONC and profile checks")
    def test_roku_uses_the_named_emitter_without_a_handset(self):
        room = self.folder / "room.jsonc"
        emitter = "infrared.sample"

        def check(key, command):
            ir = {"destination": emitter, "device": "disc", "commands": {key: command}}
            room.write_text("// Synthetic keys only\n" + json.dumps({"roku_ir": ir}), encoding="ascii")
            return self.verify("--room", str(room), "--emitter", emitter, "--checker", str(CHECKER))

        self.assertEqual(check("back", "back")["bindings"], {"roku.back": "disc.back"})
        with self.assertRaisesRegex(ValueError, "roku.back"):
            check("back", "Back")
        with self.assertRaisesRegex(ValueError, "Unknown Roku navigation key"):
            check("power", "back")
