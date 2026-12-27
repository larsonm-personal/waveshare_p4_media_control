"""Use the real Windows reader for an on-demand Denon comparison."""

import json
import time
import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from denon_peer import STEREO_HDMI, DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.errors import Problem
from desktop.room_pc.paths import READER


@unittest.skipUnless(READER.is_file(), "Build puck_receiver first")
class AudioCheckTests(RoomTest):
    async def asyncSetUp(self):
        self.peer = DenonPeer()
        host = await self.peer.serve(self)
        self.enterContext(patch.object(app, "address", return_value=host))
        self.profile.set("denon", {"host": "192.168.1.7", "model": self.peer.model})
        self.room = app.Room(self.profile)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.room.monitor.wifi = WIFI
        self.room.wifi_checked = time.monotonic()

    async def read(self, **body):
        return await self.room.api(
            SimpleNamespace(
                method="POST",
                secure=True,
                cookies={},
                match_info={"action": "denon-audio"},
                json=AsyncMock(return_value=body),
            )
        )

    async def test_fresh_readings_without_writes(self):
        before = {p: p.read_bytes() for p in self.path.rglob("*") if p.is_file()}
        reports = []
        for level in ("0", "2", "0"):
            self.peer.compression = level
            response = await self.read()
            self.assertEqual(response.status, 200)
            self.assertNotIn("192.168.", response.text)
            reports.append(json.loads(response.text))
        self.assertEqual(len({r["session"] for r in reports}), 1)
        self.assertEqual([r["settings"]["compression"]["value"] for r in reports], ["Off", "Medium", "Off"])
        first = reports[0]
        self.assertEqual((first["input"], first["codec"]), ("MPLAY", "Dolby TrueHD"))
        self.assertIsNone(first["compression_limit"])
        self.assertEqual(first["settings"]["sound"], {"value": "Dolby Atmos"})
        self.assertEqual(first["settings"]["dynamic_volume"], {"value": "Heavy"})
        self.assertEqual(first["settings"]["dynamic_eq"], {"value": True})
        self.assertEqual(self.peer.reads, 3)
        self.assertFalse(self.peer.writes)
        self.assertFalse(self.room.devices.last)
        self.assertEqual({p: p.read_bytes() for p in self.path.rglob("*") if p.is_file()}, before)

    async def test_format_and_processing_are_independent(self):
        self.peer.mode = "Dolby Surround"
        self.peer.codec = "PCM"
        self.peer.formats = STEREO_HDMI
        report = json.loads((await self.read()).text)
        self.assertEqual(report["codec"], "PCM")
        settings = report["settings"]
        self.assertEqual(settings["sound"], {"value": "Dolby Surround"})
        self.assertEqual(settings["channels"], {"value": "FL, FR"})
        self.assertEqual(settings["hdmi_in"], {"value": "2160p"})
        self.assertEqual(settings["hdr_in"], {"value": "HDR10"})
        self.assertEqual(settings["hdmi_out"], {"value": "1080p"})
        self.assertEqual(settings["hdr_out"], {"value": "SDR"})
        self.peer.formats = ""
        missing = json.loads((await self.read()).text)["settings"]
        for field in ("channels", "hdmi_in", "hdr_in", "hdmi_out", "hdr_out"):
            self.assertEqual(missing[field], {"issue": "Unavailable"})
        self.assertEqual(self.peer.reads, 2)
        self.assertFalse(self.peer.writes)

    async def test_retained_values_and_restrictions(self):
        self.peer.loudness = "0"
        for codec, limit in (("PCM", "PCM"), ("Dolby TrueHD", "LM off"), ("DTS-HD MA", "No Auto")):
            self.peer.codec = codec
            report = json.loads((await self.read()).text)
            self.assertEqual(report["compression_limit"], limit)
            self.assertEqual(report["settings"]["loudness"], {"value": False})
            self.assertEqual(report["settings"]["compression"], {"value": "Off"})
        self.assertFalse(self.peer.writes)

    async def test_refuse_commands_or_missing_signal(self):
        self.assertEqual((await self.read(command="on")).status, 400)
        self.assertFalse(self.peer.identifications)
        with (
            patch.object(app.denon, "receiver", return_value={"on": False}),
            self.assertRaisesRegex(Problem, "standby"),
        ):
            await self.read()
        self.peer.diagnostics = False
        with self.assertRaisesRegex(Problem, "steady audio"):
            await self.read()
        self.assertFalse(self.peer.writes)
