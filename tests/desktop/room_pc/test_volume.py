"""Drive actual P4 gestures and Windows HTTP commands against a local Denon."""

import asyncio
import json
import time
import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from aiohttp import web
from denon_peer import VOLUME, DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app, portal
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import controls, devices
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.errors import Problem, SettingsError
from desktop.room_pc.paths import READER
from desktop.room_pc.storage.profile import Profile
from desktop.room_pc.storage.usb_files import UsbFiles

MUTE = "/goform/formiPhoneAppMute.xml?1+Mute"
MUTE_TAP = "touch 233 55 233 55"


class LevelPeer(DenonPeer):
    def __init__(self):
        super().__init__()
        self.db = -45.0
        self.muted = False
        self.pending = None
        self.skip_reads = 0
        self.delay = 0
        self.disconnect = False
        self.zone_reads = 0

    async def handle(self, request):
        path = request.raw_path
        if self.online and path.startswith((VOLUME, MUTE)):
            self.writes.append(path)
            self.pending = path
            if self.disconnect:
                self.online = False
            if self.lost_reply:
                raise web.HTTPServiceUnavailable
            return web.Response(text="<ok/>")
        if self.online and path == "/goform/AppCommand.xml" and self.pending:
            self.zone_reads += 1
            if self.skip_reads:
                self.skip_reads -= 1
            else:
                await asyncio.sleep(self.delay)
                if self.pending.startswith(VOLUME):
                    self.db = float(self.pending.removeprefix(VOLUME))
                else:
                    self.muted = self.pending == MUTE + "On"
                self.pending = None
        return await super().handle(request)


@unittest.skipUnless(IMAGE.is_file() and READER.is_file(), "Build the live P4 and puck_receiver first")
class VolumeTests(RoomTest):
    async def asyncSetUp(self):
        self.peer = LevelPeer()
        self.host = await self.peer.serve(self)
        self.enterContext(patch.object(controls, "address", return_value=self.host))
        self.profile.set("denon", {"host": "192.168.1.10", "model": self.peer.model})
        UsbFiles(self.profile)
        self.path = self.profile.usb / "room.jsonc"
        self.config = json.loads(
            "\n".join(line for line in self.path.read_text().splitlines() if not line.startswith("//"))
        )
        self.assertIsNone(self.config["volume_ceiling_db"])
        self.config["volume_ceiling_db"] = -44.5
        self.path.write_text(json.dumps(self.config))
        self.room = app.Room(self.profile)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.room.monitor.wifi = WIFI
        self.room.devices.last["home_assistant"] = Sample({"error": "offline"})
        self.dial = self.room.dial
        await self.refresh()
        self.peer.reads = 0

    async def refresh(self):
        self.room.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        await self.dial.frame(self.room.devices.readings())

    async def gesture(self, text, *, physical=False):
        self.room.wifi_checked = time.monotonic()
        frame = await self.dial.frame(self.room.devices.readings())
        result = await self.room.input({"version": frame["version"], "gesture": text}, physical)
        self.assertEqual(result.status, 200, result.text)
        return json.loads(result.text)

    async def test_no_limit_means_display_only_even_with_a_demo_limit(self):
        self.dial.settings["volume_ceiling_db"] = None
        self.dial.current = None
        frame = await self.gesture("turn -1", physical=True)
        self.assertNotIn("inputVersion", frame)
        self.assertIn("volume_ceiling_db", "\n".join(frame["dial"]["output"]))
        self.assertIn("Set volume limit", [c[4] for c in frame["dial"]["commands"] if c[0] == "text"])
        await self.gesture(MUTE_TAP)
        self.assertEqual(self.peer.writes, [])

    async def test_physical_and_web_turns_then_mute_without_diagnostics(self):
        down = await self.gesture("turn -1", physical=True)
        self.assertIn("Denon confirmed -45.5 dB, mute off", "\n".join(down["dial"]["output"]))
        self.assertEqual(down["inputVersion"], down["dial"]["version"])
        await self.gesture("turn 1")
        await self.gesture("turn 6")
        at_limit = await self.gesture("turn 1")
        self.assertNotIn("inputVersion", at_limit)
        await self.gesture(MUTE_TAP, physical=True)
        self.assertTrue(self.peer.muted)
        await self.gesture(MUTE_TAP)
        self.assertFalse(self.peer.muted)
        self.assertEqual(
            self.peer.writes,
            [VOLUME + "-45.5", VOLUME + "-45.0", VOLUME + "-44.5", MUTE + "On", MUTE + "Off"],
        )
        self.assertEqual(self.peer.reads, 0)
        self.assertIn("signal", self.room.devices.readings()["denon"])

    async def test_turn_preempts_background_formats_but_never_queues_behind_manual_check(self):
        started = asyncio.Event()

        async def slow_poll(*_):
            started.set()
            await asyncio.Event().wait()

        with patch.object(devices, "receiver", slow_poll):
            self.room.monitor.poll()
            await asyncio.wait_for(started.wait(), timeout=2)
            frame = await self.gesture("turn -1")
            self.assertTrue(self.room.monitor.tasks["denon"].cancelled())
            self.assertEqual(frame.get("inputVersion"), frame["dial"]["version"], frame["dial"]["output"])

        async with self.room.devices.locks["denon"]:
            frame = await self.gesture("turn 1")
            self.assertNotIn("inputVersion", frame)
        self.assertEqual(self.peer.writes, [VOLUME + "-45.5"])

    async def test_remote_wins_and_cannot_unmute_above_limit(self):
        self.peer.db = -40.0
        frame = await self.gesture("turn 1")
        self.assertNotIn("inputVersion", frame)
        self.assertEqual(self.room.devices.readings()["denon"]["db"], -40.0)
        self.assertEqual(self.peer.writes, [])
        await self.gesture(MUTE_TAP)
        frame = await self.gesture(MUTE_TAP)
        self.assertNotIn("inputVersion", frame)
        self.assertEqual(self.peer.writes, [MUTE + "On"])

    async def test_old_read_retries_only_the_read(self):
        self.peer.skip_reads = 1
        frame = await self.gesture("turn -2")
        self.assertIn("readback retry 1/2", "\n".join(frame["dial"]["output"]))
        self.assertEqual(frame.get("inputVersion"), frame["dial"]["version"], frame["dial"]["output"])
        self.assertEqual(self.peer.db, -46.0)
        self.peer.skip_reads = 10
        frame = await self.gesture("turn 1")
        self.assertNotIn("inputVersion", frame)
        self.assertIn("readback retry 2/2", "\n".join(frame["dial"]["output"]))
        self.assertEqual(self.peer.zone_reads, 5)
        self.assertEqual(self.peer.writes, [VOLUME + "-46.0", VOLUME + "-45.5"])

    async def test_late_read_drops_queued_turns(self):
        self.peer.delay = 1.35
        frame = await self.gesture("turn 1")
        self.assertNotIn("inputVersion", frame)
        self.assertIn("confirmation timed out", "\n".join(frame["dial"]["output"]))
        self.assertEqual(self.peer.writes, [VOLUME + "-44.5"])

    async def test_uncertain_mute_and_disconnect_never_replay(self):
        self.peer.lost_reply = True
        frame = await self.gesture(MUTE_TAP)
        self.assertNotIn("inputVersion", frame)
        self.assertTrue(self.room.devices.readings()["denon"]["muted"])
        self.peer.lost_reply = False
        self.peer.disconnect = True
        frame = await self.gesture("turn -1")
        self.assertNotIn("inputVersion", frame)
        self.assertNotIn("denon", self.room.devices.last)
        self.peer.online = True
        await self.refresh()
        self.assertEqual(self.peer.writes, [MUTE + "On", VOLUME + "-45.5"])

    async def limit(self, db, *, previous=None, owner=None):
        body = {"previous": previous or self.room.volume_limit(), "db": db}
        return await self.room.api(
            SimpleNamespace(
                method="POST",
                match_info={"action": "volume-limit"},
                secure=owner is not None,
                cookies={portal.COOKIE: owner},
                json=AsyncMock(return_value=body),
            )
        )

    async def test_setup_limit_is_shared_with_usb_and_the_running_p4(self):
        original = self.room.volume_limit()
        self.assertEqual(original["db"], -44.5)
        before = self.dial.current["version"]
        off = await self.limit(None)
        self.assertIsNone(json.loads(off.body)["volumeLimit"]["db"])
        stale = await self.room.input({"version": before, "gesture": "turn 1"}, True)
        self.assertEqual(stale.status, 409)
        await self.gesture("turn 1")
        await self.gesture(MUTE_TAP)
        self.assertEqual((await self.limit(-10, previous=original)).status, 409)
        self.assertEqual((await self.limit(-44, owner="viewer")).status, 403)

        lan = self.room.lan
        lan.site, lan.wifi, lan.checked_at = object(), WIFI, time.monotonic()
        lan.sessions = {"phone": lan.checked_at + 60}
        lan.pairing_owner = "phone"
        self.assertNotIn("volumeLimit", json.loads((await self.room.live_state(False)).body))
        saved = await self.limit(-44, owner="phone")
        self.assertEqual(json.loads(saved.body)["volumeLimit"]["db"], -44)
        reloaded = UsbFiles(Profile(self.profile.directory))
        self.assertEqual(reloaded.settings, {**self.dial.settings, "volume_ceiling_db": -44})
        self.assertEqual(reloaded.settings["demo"], self.config["demo"])
        self.assertEqual(self.peer.writes, [])
        await self.gesture("turn 6")
        self.assertEqual(self.peer.writes, [VOLUME + "-44.0"])

    async def test_limit_rejects_a_conflicting_disk_edit(self):
        edited = json.dumps({**self.config, "volume_ceiling_db": -50})
        self.path.write_text(edited)
        with self.assertRaisesRegex(SettingsError, "changed on disk"):
            await self.limit(-20)
        self.assertEqual(self.path.read_text(), edited)
        self.assertEqual(self.room.volume_limit()["db"], -44.5)
        self.assertEqual(self.peer.writes, [])

    async def test_replacement_clears_limit_only_after_verification(self):
        old = self.room.volume_limit()
        form = {"host": "192.168.1.11", "model": self.peer.model, "replace": old["host"]}
        self.room.wifi = AsyncMock(return_value=WIFI)
        self.room.start_live = AsyncMock()
        with patch.object(devices, "receiver", side_effect=Problem("offline")), self.assertRaises(Problem):
            await self.room.pair("denon", form, None, None)
        self.assertEqual(self.room.volume_limit(), old)
        reading = {**self.room.devices.last["denon"].value, "model": self.peer.model}
        with patch.object(devices, "receiver", return_value=reading):
            await self.room.pair("denon", form, None, None)
        self.assertIsNone(self.room.volume_limit()["db"])
        self.assertIsNone(UsbFiles(Profile(self.profile.directory)).settings["volume_ceiling_db"])
        self.assertEqual((await self.limit(-30, previous=old)).status, 409)
        await self.gesture("turn 1")
        self.assertEqual(self.peer.writes, [])

    async def test_invalid_ceiling_is_rejected_on_import(self):
        original = self.path.read_bytes()
        invalid = (-80, -44.25, 0.5, "-45", True)
        for value in invalid:
            with self.subTest(form=value), self.assertRaises(SettingsError):
                await self.limit(value)
            self.assertEqual(self.path.read_bytes(), original)
        for value in invalid:
            self.config["volume_ceiling_db"] = value
            self.path.write_text(json.dumps(self.config))
            with self.subTest(value=value), self.assertRaises(SettingsError):
                UsbFiles(self.profile)
