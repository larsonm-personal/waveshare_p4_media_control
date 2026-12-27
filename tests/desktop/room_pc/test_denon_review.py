"""Compare live main-zone failures and the offline receiver timeline on the P4."""

import base64
import json
import unittest
import zlib
from unittest.mock import patch

from denon_peer import STEREO_HDMI, DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator import denon_review
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import devices
from desktop.room_pc.equipment.monitor import FRESH_SECONDS
from desktop.room_pc.errors import SettingsError
from desktop.room_pc.paths import READER, ROOT


@unittest.skipUnless(READER.is_file(), "Build puck_receiver first")
class DenonReviewTests(RoomTest):
    def test_replay_keeps_poll_history_without_leaking_standby_settings(self):
        events = denon_review.observations(ROOT / "denon.example.jsonl")
        self.assertEqual(events[0], {"at_ms": 125, "read_ms": 125, "denon": {"on": False}})
        self.assertEqual(events[3]["denon"]["signal"]["codec"], "PCM")
        self.assertEqual(events[3]["denon"]["compression_limit"], "PCM")
        self.assertEqual(events[3]["denon"]["signal"]["channels"], ["FL", "FR"])
        self.assertNotIn("signal", events[4]["denon"])
        self.assertEqual(events[5]["denon"]["signal"]["codec"], "Dolby Digital")
        disc = events[5]["denon"]["signal"]
        self.assertEqual(disc["channels"], ["LFE", "FL", "C", "FR", "SL", "SR"])
        self.assertEqual((disc["hdr_in"], disc["hdr_out"]), ("HDR10", "SDR"))
        self.assertTrue(events[6]["denon"]["muted"])
        self.assertNotIn("hdr_in", events[8]["denon"]["signal"])
        self.assertEqual(events[8]["denon"]["signal"]["codec"], "PCM")
        self.assertEqual(events[8]["denon"]["sound"], "Dolby Surround")
        self.assertIn("error", events[9]["denon"])
        self.assertNotIn("muted", events[10]["denon"])
        self.assertEqual(events[-1]["denon"], {"on": False})

    def test_heos_review_keeps_only_timed_playback_fields(self):
        event = {"at_ms": 250, "state": "PLAYING", "source_id": 7, "position_ms": 0}
        row = {"at_ms": 120, "read_ms": 20, "zone": {"on": True, "input": "BT"}}
        row["heos"] = [{**event, "artist": "private", "title": "private", "player_id": 42}]
        [reading] = denon_review.decode(json.dumps(row).encode())
        self.assertEqual(reading["heos"], [event])
        self.assertNotIn("heos", reading["denon"])
        row["heos"] = [{"state": "PLAYING"}]
        with self.assertRaises(SettingsError):
            denon_review.decode(json.dumps(row).encode())

    def test_late_and_invalid_observations(self):
        path = self.path / "late.local.jsonl"
        late = {"at_ms": 6500, "read_ms": 6100, "zone": {"on": True, "input": "BD"}}
        path.write_text(json.dumps(late))
        self.assertEqual(denon_review.observations(path)[0]["denon"], {"stale": True})
        path.write_text(json.dumps(late) + "\n{}")
        with self.assertRaises(SettingsError):
            denon_review.observations(path)

    @unittest.skipUnless(IMAGE.is_file(), "Build the live P4 first")
    async def test_report_uses_real_panel_and_escapes_receiver_text(self):
        events = denon_review.observations(ROOT / "denon.example.jsonl")
        events = [events[0], events[2], events[-1]]
        events[1]["denon"]["sound"] = "</script><script>unexpected()</script>"
        panels = await denon_review.render(events)
        self.assertEqual(panels[0], panels[2])
        self.assertNotEqual(panels[0], panels[1])
        self.assertEqual(len(zlib.decompress(base64.b64decode(panels[1]))), 466 * 466 * 2)
        html = denon_review.page(events, panels)
        self.assertNotIn("<script>unexpected()", html)
        self.assertIn(panels[1], html)
        self.assertNotIn("<!-- recording -->", html)

    @unittest.skipUnless(IMAGE.is_file(), "Build the live P4 first")
    async def test_watch_loses_and_recovers_receiver_without_guessing_the_codec(self):
        peer = DenonPeer()
        host = await peer.serve(self)
        self.enterContext(patch.object(devices, "address", return_value=host))
        self.profile.set("denon", {"host": "192.168.1.10", "model": peer.model})
        room = app.Room(self.profile)
        self.addAsyncCleanup(room.close_watch, None)

        async def labels(refresh=True):
            if refresh:
                await room.devices.refresh("denon", WIFI)
            frame = await room.dial.frame(room.devices.readings())
            return [cmd[4] for cmd in frame["commands"] if cmd[0] == "text"]

        peer.codec, peer.mode = "PCM", "Dolby Surround"
        self.assertIn("PCM", await labels())
        peer.formats = STEREO_HDMI
        stereo = await labels()
        self.assertIn("PCM  2.0", stereo)
        self.assertIn("2160p HDR10", stereo)
        self.assertNotIn("1080p SDR", stereo)
        peer.codec = ""
        video_only = await labels()
        self.assertNotIn("PCM  2.0", video_only)
        self.assertNotIn(peer.mode, video_only)
        self.assertIn("2160p HDR10", video_only)
        peer.source, peer.diagnostics = "BD", False
        switched = await labels()
        self.assertIn("Blu-ray", switched)
        self.assertNotIn("PCM", switched)
        self.assertNotIn("2160p HDR10", switched)
        self.assertNotIn(peer.mode, switched)
        room.devices.last["denon"].received -= FRESH_SECONDS
        self.assertIn("Reading expired", await labels(refresh=False))
        peer.online = False
        self.assertIn("No receiver data", await labels())
        peer.online = peer.diagnostics = True
        peer.formats = ""
        peer.codec = "Dolby Digital"
        self.assertIn(peer.codec, await labels())
        self.assertEqual(peer.writes, [])
