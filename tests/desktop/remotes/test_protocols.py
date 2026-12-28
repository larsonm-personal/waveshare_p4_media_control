"""Exercise the real reader, a synthetic pinned catalog and a private test journal."""

import hashlib
import json
import os
import tempfile
import unittest
from contextlib import closing
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from desktop.remotes import catalog, infrared, pack
from modules.closet_ir import catalog_cli, ir_pack, ir_trial
from modules.closet_ir.tests.pack_sample import record
from third_party.python import openinfrared

CHECKER = Path(os.environ["PUCK_REMOTE_CHECKER"])
PROFILES = catalog.PROFILES


class Commands(unittest.TestCase):
    def test_editing_a_command_changes_the_installed_key_without_moving_the_button(self):
        choice = {"profile": "lg-ai-mr26ga-us", "revision": 1}
        source = PROFILES / choice["profile"] / "profile.jsonc"
        doc = catalog.validate(CHECKER, source.read_bytes())
        button = next(key for key in doc["buttons"] if key["id"] == "up")
        self.assertEqual(button["ip"]["command"], "UP")
        button["ip"]["command"] = "DOWN"
        payload = json.dumps(choice) + "\n" + json.dumps(doc)
        bound = catalog.validate(CHECKER, payload.encode(), "--bind", "tv")
        edited = next(key for key in bound["buttons"] if key["id"] == "up")
        self.assertEqual(edited["action"], {"action": "remote.key", "key": "down"})
        self.assertEqual(edited["polygon"], button["polygon"])
        self.assertEqual(bound["image"], doc["image"])

    def test_every_stock_command_compiles_to_the_described_operation(self):
        for profile in catalog.load(CHECKER, PROFILES):
            role = profile["device"]
            choice = {"profile": profile["id"], "revision": profile["revision"]}
            bound, _ = pack.read_selection(CHECKER, PROFILES, role, choice)
            self.assertNotIn("ir", bound)
            self.assertNotIn("ip", bound)
            if role == "shield":
                self.assertNotIn("ir", profile)
            else:
                self.assertEqual(profile["ir"]["revision"], openinfrared.REVISION)
            if role == "disc":
                self.assertNotIn("ip", profile)
            for key, actual in zip(profile["buttons"], bound["buttons"], strict=True):
                with self.subTest(profile=profile["id"], key=key["id"]):
                    self.assertEqual(key.get("action"), actual.get("action"))
                    self.assertTrue({"ip", "ir", "ir_allowed"}.isdisjoint(actual))
                    if "ir" in key:
                        self.assertIsInstance(key["ir_allowed"], bool)
                    if "unavailable" in key:
                        self.assertNotIn("ip", key)
                        self.assertFalse(key.get("ir_allowed", False))
                    if key["id"] == "power" and role != "shield":
                        self.assertIn("ir", key)
                        self.assertFalse(key["ir_allowed"])
                    if key["id"] == "select":
                        self.assertEqual(actual["action"], {"action": "remote.key", "key": "select"})
                        if role != "disc":
                            commands = {"shield": "DPAD_CENTER", "tv": "ENTER", "receiver": "MNENT"}
                            self.assertEqual(key["ip"]["command"], commands[role])
                    if key["id"] == "bluray":
                        self.assertEqual(key["ip"]["command"], "SIBD")
                        self.assertEqual(actual["action"], {"action": "receiver.input", "value": "BD"})

    def test_input_references_and_ambiguous_names(self):
        profiles = {p["id"]: p for p in catalog.load(CHECKER, PROFILES)}
        denon = profiles["denon-rc1262"]
        self.assertEqual(denon["ir"]["profile"], "AV Receiver/Denon/DNK-04-01")
        keys = {k["id"]: k for k in denon["buttons"]}
        self.assertEqual(keys["bluetooth"]["ir"], {"button": "INPUT BLUETOOTH"})
        self.assertEqual(keys["heos"]["ir"]["button"], "INPUT NET")
        self.assertEqual(keys["heos"]["ir"]["profile"], "AV Receiver/Denon/DNK-04-05")
        self.assertIn("HEOS", keys["heos"]["ir"]["uncertainty"])
        self.assertEqual(keys["game_input"]["ir"]["button"], "INPUT GAME")
        self.assertNotIn("ir", keys["game"])
        for key in keys.values():
            if key.get("action", {}).get("action") == "receiver.input":
                self.assertIn("ir", key)
                self.assertFalse(key["ir_allowed"])
        self.assertTrue(keys["select"]["ir_allowed"])
        self.assertFalse(keys["volume_up"]["ir_allowed"])
        self.assertFalse(keys["quick_1"]["ir_allowed"])


class CatalogBinding(unittest.TestCase):
    def setUp(self):
        path = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.room = path / "room.jsonc"
        self.archive = path / "catalog.zip"
        library = path / "commands.local.json"
        journal = path / "trials.local.sqlite3"
        self.choice = {"profile": "lg-ai-mr26ga-us", "revision": 1}
        source = PROFILES / self.choice["profile"] / "profile.jsonc"
        profile = catalog.validate(CHECKER, source.read_bytes())
        files = {}
        for key in profile["buttons"]:
            if "ir" in key:
                ref = {**profile["ir"], **key["ir"]}
                # Identical frames deliberately test exact profile and alias matching.
                files.setdefault(ref["profile"], {})[ref["button"]] = (
                    "0000 006D 0002 0000 0010 0020 0010 0B19"
                )
        with ZipFile(self.archive, "w") as archive:
            for name, entries in files.items():
                archive.writestr(f"database-{openinfrared.REVISION}/{name}.json", json.dumps(entries))
        self.enterContext(
            patch.object(openinfrared, "SHA256", hashlib.sha256(self.archive.read_bytes()).hexdigest())
        )
        self.enterContext(patch.object(openinfrared, "urlopen", side_effect=AssertionError))
        ids = []
        with closing(ir_trial.journal(journal)) as db:
            for profile, label, name in (
                ("NEC-04", "OK", "tv.confirm"),
                ("LG_32LF650V", "Back", "tv.return"),
                ("NEC-04", "VOLUME +", "tv.louder"),
                ("NEC-04", "POWER TOGGLE", "tv.power"),
                ("LG_MR21GC_Magic_Remote", "Disney+", "tv.disney"),
            ):
                catalog_cli.main(
                    [
                        "--archive",
                        str(self.archive),
                        "save",
                        "TV/LG/" + profile,
                        label,
                        name,
                        "--library",
                        str(library),
                    ]
                )
                ids.append(record(db, library, name))
        self.selected = ir_pack.select(ids[:2], library, journal)
        self.blocked = ir_pack.select(ids[2:], library, journal)

    def preview(self):
        previous = json.dumps({"remotes": {"tv": self.choice}})
        self.room.write_text(previous)
        result = infrared.propose(
            CHECKER, PROFILES, self.room, "tv", "infrared.test", "ip_first", self.selected, self.archive
        )
        self.assertEqual(self.room.read_text(), previous)
        return result["tv"]["ir"]

    def test_verified_selection_preserves_local_names(self):
        current = {"destination": "infrared.test", "device": "tv", "commands": {"home": "custom"}}
        self.choice["ir"] = current
        self.assertEqual(
            self.preview(), {**current, "commands": {"select": "confirm", "back": "return", "home": "custom"}}
        )
        current["commands"]["back"] = "mine"
        with self.assertRaisesRegex(ValueError, "learned command"):
            self.preview()

    def test_overrides_and_stale_sources_are_never_reassigned(self):
        self.choice["overrides"] = {"select": {"action": {"action": "remote.ir"}}}
        with self.assertRaisesRegex(ValueError, "exact catalog"):
            self.preview()
        del self.choice["overrides"]
        trial, frame = self.selected["tv.confirm"]
        trial["command"]["origin"]["profile"] = "TV/LG/Other"
        with self.assertRaisesRegex(ValueError, "exact catalog"):
            self.preview()
        trial["command"]["origin"]["profile"] = "TV/LG/NEC-04"
        frame["carrier_hz"] += 1
        with self.assertRaisesRegex(ValueError, "exact catalog"):
            self.preview()
        trial["node"] = "different"
        with self.assertRaisesRegex(ValueError, "one emitter"):
            self.preview()

    def test_worked_trials_cannot_bind_protected_disabled_or_hidden_keys(self):
        original = self.selected
        for name in ("tv.power", "tv.louder", "tv.disney"):
            with self.subTest(name=name):
                self.selected = {**original, name: self.blocked[name]}
                self.choice["hide_tags"] = []
                with self.assertRaisesRegex(ValueError, "reference only"):
                    self.preview()
        self.choice["hide_tags"] = ["app_shortcut"]
        with self.assertRaisesRegex(ValueError, "exact catalog"):
            self.preview()

    def test_digest_is_required(self):
        self.archive.write_bytes(b"stale")
        with self.assertRaisesRegex(ValueError, "pinned SHA"):
            self.preview()
