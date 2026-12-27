"""Feed the P4 measured Cast samples on a paired, simulated Shield route."""

import asyncio
import json
import sys
import time
import unittest
from contextlib import asynccontextmanager
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import cast
from desktop.room_pc.equipment.monitor import Sample

TRACK = {"state": "PLAYING", "position_ms": 30000, "duration_ms": 120000, "codecs": "avc1, mp4a"}


def texts(frame):
    return [cmd[4] for cmd in frame["commands"] if cmd[0] == "text"]


@unittest.skipUnless(IMAGE.exists(), "Build the live P4 first")
class CastTests(RoomTest):
    def setUp(self):
        super().setUp()
        self.profile.set("shield", {"host": "192.168.1.4"})
        self.room = app.Room(self.profile)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.room.active_wifi = lambda: self.room.monitor.wifi
        self.room.monitor.wifi = WIFI
        self.devices = self.room.devices
        self.devices.shield = SimpleNamespace(revision=1)
        self.devices.last.update(
            shield=Sample({"on": True, "app_id": "example.player", "revision": 1}),
            denon=Sample(
                {
                    "on": True,
                    "input": "MPLAY",
                    "muted": False,
                    "db": -55,
                    "signal": {"codec": "PCM", "hdmi_in": "1080p"},
                }
            ),
        )
        self.dial = self.room.dial

    async def test_clock_only_changes_the_readout(self):
        readings = self.devices.readings()
        before = await self.dial.frame(readings)
        self.assertTrue(before["castReady"])
        playing = {**readings, "cast": {"playback": TRACK}}
        first = await self.dial.frame(playing)
        self.assertIn("25%", texts(first))
        self.assertIn("-1:30", texts(first))
        self.assertIn("PCM", texts(first))
        self.assertEqual(first["version"], before["version"])
        self.assertEqual(first["navigation"], before["navigation"])
        playing_pixels = await self.dial.panel()
        paused = {**TRACK, "state": "PAUSED", "position_ms": 90000}
        frame = await self.dial.frame({**readings, "cast": {"playback": paused}})
        self.assertIn("75%", texts(frame))
        self.assertIn("-0:30", texts(frame))
        self.assertEqual(frame["version"], first["version"])
        self.assertNotEqual(playing_pixels, await self.dial.panel())
        for sample in (
            {"playback": {**TRACK, "stream_type": "LIVE"}},
            {"playback": {**TRACK, "duration_ms": None}},
            {"playback": {**TRACK, "position_ms": 120001}},
            {"playback": {**TRACK, "state": "IDLE"}},
            {"playback": TRACK, "active_input": False},
            {"playback": TRACK, "hdmi_standby": True},
            {},
        ):
            frame = await self.dial.frame({**readings, "cast": sample})
            self.assertEqual(texts(frame), texts(before), sample)
        for other in (
            {"denon": {"on": True, "input": "BD"}},
            {"shield": {"on": False}},
            {"tv": {"on": True, "app_id": "tv.player"}},
        ):
            frame = await self.dial.frame({**playing, **other})
            self.assertFalse(frame["castReady"], other)
            self.assertNotIn("25%", texts(frame))
        self.assertFalse(self.dial.output)

    async def start(self, sample):
        started = asyncio.Event()

        @asynccontextmanager
        async def connection(host):
            self.assertEqual(host, "192.168.1.4")

            async def read():
                started.set()
                return await sample

            yield read

        self.enterContext(patch.object(cast, "connection", connection))
        self.enterContext(patch.object(cast, "PYTHON", Path(sys.executable)))
        await self.dial.frame(self.devices.readings())
        response = await self.room.watch_cast({"action": "start"}, False, "browser")
        self.assertEqual(response.status, 200, response.text)
        await asyncio.wait_for(started.wait(), 1)

    async def test_late_cast_reply_cannot_follow_an_input_change(self):
        reply = asyncio.get_running_loop().create_future()
        await self.start(reply)
        self.devices.last["denon"] = Sample({"on": True, "input": "BD"})
        reply.set_result({"playback": TRACK})
        await asyncio.wait_for(self.devices.cast.task, 1)
        self.assertNotIn("cast", self.devices.readings())
        self.assertIn("changed", self.devices.cast.message)
        await self.dial.frame(self.devices.readings())
        refused = await self.room.watch_cast({"action": "start"}, False, "browser")
        self.assertEqual(refused.status, 409)
        self.assertFalse(self.dial.output)

    async def test_expiry_and_app_change_clear_the_clock(self):
        sample = asyncio.get_running_loop().create_future()
        sample.set_result({"playback": {**TRACK, "title": "private"}, "cast_app_id": "private"})
        await self.start(sample)
        state = json.loads((await self.room.live_state(False)).body)
        self.assertNotIn("private", json.dumps(state))
        self.assertIn("25%", texts(state["dial"]))
        self.devices.cast.expires = time.monotonic()
        self.assertNotIn("25%", texts(await self.dial.frame(self.devices.readings())))
        self.devices.shield.revision += 2  # Switch apps and return between monitor samples.
        self.assertNotIn("cast", self.devices.readings())
        self.assertIsNone(self.devices.cast.task)
        self.assertIn("changed", self.devices.cast.message)

    async def test_wifi_loss_cancels_a_pending_read(self):
        pending = asyncio.get_running_loop().create_future()
        await self.start(pending)
        await self.room.monitor.check(None)
        self.assertTrue(pending.cancelled())
        self.assertIsNone(self.devices.cast.task)
        self.assertNotIn("cast", self.devices.readings())

    async def test_retry_limit_stops_just_the_cast_reader(self):
        reply = asyncio.get_running_loop().create_future()
        await self.start(reply)
        reply.set_result({"unavailable": True, "attempt": 3, "limit": 3})
        await asyncio.wait_for(self.devices.cast.task, 1)
        self.assertIsNone(self.devices.cast.task)
        self.assertIn("3 attempts", self.devices.cast.message)
        self.assertTrue(self.room.monitor.status()["active"])
        self.assertIn("denon", self.devices.readings())
