"""Compare observations without launching a room, emulator, or network peer."""

import hashlib
import json
import os
import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from tools import denon_info
from tools.denon_info import READER, ROOT

REPLAY = Path(os.environ.get("PUCK_RECEIVER", READER))


class NotesTests(unittest.TestCase):
    def setUp(self):
        self.event = {
            "at_ms": 2500,
            "read_ms": 250,
            "denon": {"on": True, "sound": "Stereo", "signal": {"channels": ["FL", "FR"]}},
        }
        self.note = {**self.event, "reading": 1, "note": "INFO sound=Stereo | channels=fr, fl | codec=Stereo"}

    def test_mode_cannot_supply_codec_and_comments_are_private(self):
        notes = [{**self.note, "note": "Private comment"}, self.note]
        report = denon_info.review([self.event], denon_info.marked(notes))
        self.assertEqual(report["counts"], {"match": 2, "different": 0, "unavailable": 1})
        self.assertNotIn("Private", json.dumps(report))
        fields = report["readings"][0]["fields"]
        self.assertIsNone(fields["codec"]["reported"])

    def test_reject_different_recording_duplicates_and_unmarked_notes(self):
        for edit in (
            {"at_ms": 0},
            {"read_ms": 1},
            {"denon": {"on": False}},
            {"reading": 0},
            {"reading": True},
            {"reading": 2},
            {"note": "Free text"},
        ):
            with self.subTest(edit=edit), self.assertRaises(ValueError):
                denon_info.review([self.event], denon_info.marked([{**self.note, **edit}]))
        with self.assertRaises(ValueError):
            denon_info.review([self.event], denon_info.marked([self.note, self.note]))

    def test_webmin_notes_require_same_recording_and_time(self):
        data = b"recording"
        notes = [{"reading": 1, "at_ms": 2500, "note": "INFO sound=Stereo"}]
        document = {"sha256": hashlib.sha256(data).hexdigest(), "notes": notes}
        events = [self.event]

        def check(source):
            return denon_info.review(events, denon_info.webmin_checks(document, source, events))

        self.assertEqual(check(data)["counts"]["match"], 1)
        with self.assertRaisesRegex(ValueError, "different receiver recording"):
            check(b"another recording")
        notes[0]["at_ms"] = 2501
        with self.assertRaisesRegex(ValueError, "different time"):
            check(data)

    def test_front_panel_level_uses_the_observed_scale(self):
        for db, level in [(-80, 0), (-46.5, 33.5), (0, 80), (18, 98)]:
            event = {"denon": {"on": True, "db": db}}
            field = denon_info.compare(event, f"level={level}")["level"]
            self.assertEqual(field, {"seen": level, "reported": level, "status": "match"})
        self.assertEqual(denon_info.compare(self.event, "level=80")["level"]["status"], "unavailable")
        for text in [
            "level=-1",
            "level=98.5",
            "level=35.25",
            "level=3e1",
            "level=0x10",
            "level=Infinity",
            "level=33.5 | db=-46.5",
            "DB=-46.5 | LEVEL=33.5",
        ]:
            with self.subTest(text=text), self.assertRaises(ValueError):
                denon_info.compare(self.event, text)

    def test_bad_observation_is_not_a_match(self):
        for text in ("db=nan", "muted=0", "channels=FR,FR", "codec=", "sound=x | SOUND=x", "format=PCM"):
            with self.subTest(text=text), self.assertRaises(ValueError):
                denon_info.compare(self.event, text)


@unittest.skipUnless(REPLAY.is_file(), "Build puck_receiver for the native replay checks")
class NativeReplayTests(unittest.TestCase):
    def setUp(self):
        self.enterContext(patch.object(denon_info, "READER", REPLAY))

    def test_no_device_or_conversion_entry_points(self):
        for args in ([], ["--record"], ["invalid", "model", "--apply"], ["invalid", "model", "--zone"]):
            with self.subTest(args=args):
                result = subprocess.run(
                    [REPLAY, *args], input=b"[]", capture_output=True, timeout=5, check=False
                )
                self.assertEqual((result.returncode, result.stdout, result.stderr), (2, b"", b""))

    def test_invalid_replay_is_redacted(self):
        result = subprocess.run(
            [REPLAY, "--replay"], input=b"private-invalid-line\n", capture_output=True, timeout=5, check=False
        )
        self.assertEqual((result.returncode, result.stdout, result.stderr), (1, b"", b""))

    def test_compare_front_panel_and_separate_input_from_output(self):
        example = ROOT / "denon.example.jsonl"
        before = example.read_bytes()
        report = denon_info.main(
            [
                str(example),
                "--check",
                "1",
                "on=off | db=-45",
                "--check",
                "4",
                "codec=PCM | muted=off | db=-46.5 | dynamic_eq=on",
                "--check",
                "5",
                "input=BD | codec=PCM",
                "--check",
                "6",
                "hdr_in=HDR10 | hdr_out=SDR | codec=Dolby Digital | rate=48 kHz | channels=LFE FL C FR SL SR",
                "--check",
                "7",
                "muted=on",
                "--check",
                "9",
                "codec=PCM | sound=Dolby Surround | hdr_in=HDR10 | hdmi_out=1080p",
                "--check",
                "10",
                "on=off",
                "--check",
                "11",
                "muted=off",
            ]
        )
        self.assertEqual(example.read_bytes(), before)
        self.assertEqual(report["counts"], {"match": 14, "different": 1, "unavailable": 5})
        rows = report["readings"]
        self.assertEqual(rows[0]["state"], "standby")
        self.assertEqual(rows[5]["fields"]["hdmi_out"]["reported"], "2160p")
        self.assertEqual(rows[6]["state"], "unavailable")

    def test_front_panel_notes_follow_mute_standby_and_failure(self):
        example = ROOT / "denon.example.jsonl"
        notes = Path(self.enterContext(TemporaryDirectory())) / "denon-notes.local.json"
        document = {
            "sha256": hashlib.sha256(example.read_bytes()).hexdigest(),
            "notes": [
                {"reading": 1, "at_ms": 125, "note": "INFO level=35"},
                {"reading": 4, "at_ms": 4375, "note": "INFO level=33.5 | muted=off"},
                {"reading": 7, "at_ms": 8625, "note": "INFO level=34 | muted=on"},
                {"reading": 10, "at_ms": 14625, "note": "INFO level=35"},
            ],
        }
        notes.write_text(json.dumps(document), encoding="ascii")
        report = denon_info.main([str(example), "--notes", str(notes)])
        self.assertEqual(report["counts"], {"match": 3, "different": 1, "unavailable": 2})
        self.assertEqual(report["readings"][2]["fields"]["level"]["reported"], 33.5)

    def test_combined_polls_expiry_and_notes_export(self):
        folder = Path(self.enterContext(TemporaryDirectory()))
        path = folder / "receiver.local.jsonl"
        notes = folder / "denon-notes.local.json"
        zone = {"on": True, "input": "BD", "mode": "Stereo"}
        samples = [
            {"at_ms": 1000, "read_ms": 100, "zone": zone, "signal": {"codec": "PCM"}},
            {"at_ms": 1500, "read_ms": 120, "zone": zone, "combined": True},
            {"at_ms": 9000, "read_ms": 6100, "zone": zone},
        ]
        path.write_text("\n".join(map(json.dumps, samples)), encoding="ascii")
        events = denon_info.replay(path)
        notes.write_text(
            json.dumps(
                [
                    {**events[1], "reading": 2, "note": "INFO codec=PCM"},
                    {**events[2], "reading": 3, "note": "INFO on=on"},
                ]
            ),
            encoding="ascii",
        )
        result = denon_info.main([str(path), "--notes", str(notes)])
        self.assertEqual(result["counts"]["unavailable"], 2)
        self.assertEqual(result["readings"][1]["state"], "expired")
        path.write_text("{}", encoding="ascii")
        with self.assertRaisesRegex(ValueError, "replay"):
            denon_info.replay(path)
