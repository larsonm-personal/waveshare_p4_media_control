"""Record only fresh receiver polls and replay the download through the native reader."""

import asyncio
import json
import time
import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from denon_peer import STEREO_HDMI, DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator import denon_review
from desktop.room_pc.equipment import denon, devices
from desktop.room_pc.equipment.monitor import ATTEMPTS, Sample
from desktop.room_pc.equipment.recording import DenonRecording
from desktop.room_pc.paths import READER


class RecordingTests(RoomTest):
    def setUp(self):
        super().setUp()
        self.profile.set("denon", {"host": "192.168.1.7", "model": "AVR-X3900H"})
        self.room = app.Room(self.profile, load=False)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.watch = self.room.monitor
        self.watch.wifi = WIFI
        self.room.wifi_checked = time.monotonic()

    async def request(self, action, owner="phone"):
        return await self.room.api(
            SimpleNamespace(
                method="POST",
                secure=True,
                cookies={app.COOKIE: owner},
                match_info={"action": "denon-recording"},
                json=AsyncMock(return_value={"action": action}),
            )
        )

    async def poll(self):
        self.watch.poll()
        await self.watch.tasks["denon"]

    @unittest.skipUnless(READER.is_file(), "Build puck_receiver first")
    async def test_record_next_active_poll_and_replay_through_outage(self):
        peer = DenonPeer()
        host = await peer.serve(self)
        self.enterContext(patch.object(devices, "address", return_value=host))
        peer.power = "STANDBY"
        self.assertEqual((await self.request("start")).status, 200)
        self.assertEqual(peer.identifications, 0)
        await self.poll()
        self.assertEqual(self.watch.recording.status("phone")["phase"], "waiting")
        self.assertEqual((await self.request("download")).status, 409)

        peer.power, peer.source, peer.formats = "ON", "Family room", STEREO_HDMI
        await self.poll()
        peer.muted = False
        await self.poll()
        peer.online = False
        await self.poll()
        peer.online, peer.source = True, "BD"
        await self.poll()
        peer.power = "STANDBY"
        await self.poll()
        self.assertEqual(self.watch.recording.status("phone")["phase"], "ready")
        self.assertEqual((await self.request("download", "other")).status, 409)
        response = await self.request("download")
        self.assertEqual(response.status, 200)
        text = json.loads(response.body)["text"]
        for private in ("Family room", "192.168.", "127.0.0.", peer.model, "phone", "attempt", "error"):
            self.assertNotIn(private, text)
        path = self.path / "session.local.jsonl"
        path.write_text(text, encoding="utf-8", newline="")
        events = denon_review.observations(path)
        self.assertEqual(len(events), 5)
        first, second, failed, recovered, off = [e["denon"] for e in events]
        self.assertEqual(first["input"], "Input 1")
        self.assertEqual(first["input"], second["input"])
        self.assertTrue(first["muted"])
        self.assertFalse(second["muted"])
        self.assertEqual(first["signal"]["hdr_in"], "HDR10")
        self.assertIn("error", failed)
        self.assertEqual(recovered["input"], "BD")
        self.assertEqual(off, {"on": False})
        self.assertEqual(peer.identifications, 5)
        self.assertEqual(peer.writes, [])

    @unittest.skipUnless(READER.is_file(), "Build puck_receiver first")
    async def test_combined_polls_clear_missing_formats_and_recover_after_outage(self):
        zone = {"on": True, "input": "BD", "sound": "Stereo"}
        stereo = {**zone, "signal": {"codec": "PCM"}}
        recovered = {**zone, "signal": {"codec": "Dolby TrueHD"}}
        samples = [
            {"start_ms": ms, "at_ms": ms + 50, "denon": reading}
            for ms, reading in zip(range(0, 15000, 3000), (stereo, stereo, zone, {}, recovered), strict=True)
        ]
        text = await denon.recording(samples)
        events = denon_review.decode(text.encode())
        self.assertEqual(events[1]["denon"]["signal"]["codec"], "PCM")
        self.assertNotIn("signal", events[2]["denon"])
        self.assertIn("error", events[3]["denon"])
        self.assertEqual(events[4]["denon"]["signal"]["codec"], "Dolby TrueHD")

    async def test_discard_in_flight_and_finish_during_pause(self):
        delayed = asyncio.get_running_loop().create_future()

        async def read(*_args):
            return await delayed

        with patch.object(devices, "receiver", side_effect=read):
            await self.request("start")
            self.watch.poll()
            await asyncio.sleep(0)
            self.assertEqual((await self.request("discard", "other")).status, 409)
            await self.request("discard")
            await self.request("start")
            delayed.set_result({"on": True, "input": "BD"})
            await self.watch.tasks["denon"]
            self.assertFalse(self.watch.recording.samples)
            await self.poll()
        await self.watch.stop()
        self.assertEqual(self.watch.recording.status("phone")["phase"], "ready")
        self.assertEqual(len(self.watch.recording.samples), 1)
        self.assertEqual((await self.request("discard")).status, 200)
        self.assertEqual((await self.request("start")).status, 409)

    async def test_stops_with_receiver_retries_even_if_other_devices_keep_polling(self):
        await self.request("start")
        with patch.object(devices, "receiver", return_value={"on": True}) as read:
            await self.poll()
            read.side_effect = OSError("offline")
            for _ in range(ATTEMPTS + 1):
                await self.poll()
        self.assertEqual(read.await_count, 1 + ATTEMPTS)
        self.assertTrue(self.watch.status()["active"])
        capture = self.watch.recording
        self.assertEqual(capture.status("phone")["phase"], "ready")
        self.assertEqual([row["denon"] for row in capture.samples], [{"on": True}] + [{}] * ATTEMPTS)

    def test_deadlines_and_elapsed_times(self):
        capture = DenonRecording(None)
        capture.observe(capture.deadline - 1, Sample({"on": True}, received=capture.deadline))
        self.assertEqual(capture.status(None)["phase"], "empty")
        capture = DenonRecording(None)
        start = time.monotonic()
        for offset in (0, 3, 60):
            capture.observe(start + offset, Sample({"on": True}, received=start + offset + 0.125))
        self.assertEqual(capture.status(None)["phase"], "ready")
        self.assertEqual([row["at_ms"] for row in capture.samples], [125, 3125])
        self.assertEqual([row["start_ms"] for row in capture.samples], [0, 3000])
