"""Exercise the emulated P4 and Windows HTTP bridge against a local receiver."""

import asyncio
import json
import time
import unittest
from unittest.mock import patch

from denon_peer import AUTO, MEDIUM, OFF, DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import controls, devices
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.paths import READER


@unittest.skipUnless(IMAGE.is_file() and READER.is_file(), "Build the live P4 and puck_receiver first")
class CompressionTests(RoomTest):
    async def asyncSetUp(self):
        self.peer = DenonPeer()
        self.host = await self.peer.serve(self)
        for adapter in (controls, devices):
            self.enterContext(patch.object(adapter, "address", return_value=self.host))
        self.profile.set("denon", {"host": "192.168.1.10", "model": "AVR-X3900H"})
        self.room = app.Room(self.profile)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.room.monitor.wifi = WIFI
        self.dial = self.room.dial
        pages = self.dial.settings["pages"]
        for slot, level in (("top", "auto"), ("right", "medium"), ("left", "off")):
            pages["home"][slot] = {"device": "denon", "action": "compression", "value": level}
        self.dial.drive.write("pages", pages)
        self.dial.settings["scene_worker"] = {"max_attempts": 2, "timeout_ms": 1500}
        self.room.devices.last["home_assistant"] = Sample({"error": "offline"})
        await self.refresh()

    async def refresh(self):
        shown = await controls.receiver(self.host, "AVR-X3900H")
        self.room.devices.last["denon"] = Sample(shown)
        return await self.dial.frame(self.room.devices.readings())

    async def tap(self, x=411, y=233, *, physical=False):
        return await self.gesture(f"touch {x} {y} {x} {y}", physical)

    async def gesture(self, text, physical):
        self.room.wifi_checked = time.monotonic()
        frame = await self.dial.frame(self.room.devices.readings())
        result = await self.room.input({"version": frame["version"], "gesture": text}, physical)
        self.assertEqual(result.status, 200, result.text)
        return self.dial.current["commands"]

    async def bind_picker(self):
        pages = self.dial.settings["pages"]
        pages["home"]["top"] = {"device": "denon", "action": "compression", "choose": True}
        self.dial.drive.write("pages", pages)
        self.dial.current = None
        await self.refresh()

    async def test_favorites_owns_its_compression_picker(self):
        pages = self.dial.settings["pages"]
        pages["home"]["right"] = {"action": "page.open", "page": "favorites"}
        pages["favorites"]["top"] = {"device": "denon", "action": "compression", "choose": True}
        self.dial.drive.write("pages", pages)
        self.dial.current = None
        await self.refresh()
        await self.tap()
        self.assertEqual(self.dial.page, "favorites")
        await self.tap(233, 55, physical=True)
        self.assertEqual(self.dial.page, "choices")
        await self.tap(233, 411)
        self.assertEqual(self.dial.page, "favorites")
        self.assertEqual(self.peer.writes, [])
        await self.tap(233, 55)
        await self.tap(233, 263, physical=True)
        self.assertEqual(self.dial.page, "favorites")
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM])

    async def test_shortcut_and_button_share_the_receiver_worker(self):
        pages = self.dial.settings["pages"]
        pages["shortcuts"] = [
            {"mods": ["ctrl"], "key": "1", "bind": pages["home"]["right"]},
            {
                "mods": ["alt", "shift"],
                "key": "comma",
                "bind": {"device": "denon", "action": "compression", "choose": True},
            },
        ]
        pages["keypad"]["keyboard"] = "off"
        self.dial.drive.write("pages", pages)
        self.dial.current = None

        async def press(usage=30, modifier="ctrl", *, shift=False):
            frame = await self.refresh()
            self.assertTrue(frame["shortcuts"])
            self.assertFalse(frame["follow"])
            self.room.wifi_checked = time.monotonic()
            result = await self.room.input(
                {"version": frame["version"], "usage": usage, "modifier": modifier, "shift": shift}, False
            )
            self.assertEqual(result.status, 200, result.text)

        await press(shift=True)
        await press(54, "alt", shift=True)
        self.assertEqual(self.dial.page, "choices")
        await press()  # No shortcut while choosing a value.
        await self.tap(233, 411)
        self.assertEqual(self.peer.writes, [])
        await press()
        self.assertIn("Medium confirmed", self.log())
        await self.tap()
        self.assertIn("Medium already set", self.log())
        await self.tap(55, 233)
        self.peer.codec = "PCM"
        await press()
        self.assertIn("Shortcut unavailable", self.log())
        self.assertIn("PCM", self.log())
        self.assertIsNone(self.dial.check_at)
        self.peer.codec = "Dolby TrueHD"
        await self.refresh()
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM, OFF])
        await self.tap()
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM, OFF, MEDIUM])

    async def test_audio_check_follows_fixed_buttons_on_the_emulated_p4(self):
        self.enterContext(patch.object(app, "address", return_value=self.host))

        async def sample():
            self.room.wifi_checked = time.monotonic()
            report = await self.room.receiver_check("denon-audio")
            return json.loads(report.text)["settings"]

        original = await sample()
        self.assertEqual(original["compression"]["value"], "Off")
        await self.tap(physical=True)
        self.assertEqual(await sample(), {**original, "compression": {"value": "Medium"}})
        await self.tap(55, 233)
        self.assertEqual(await sample(), original)
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM, OFF])

    async def test_chooser_owns_plain_keys_when_player_follow_is_off(self):
        await self.bind_picker()

        async def send(**form):
            frame = await self.dial.frame(self.room.devices.readings())
            self.room.wifi_checked = time.monotonic()
            response = await self.room.input({"version": frame["version"], **form}, False)
            self.assertEqual(response.status, 200, response.text)

        await send(follow=False)
        await self.tap(233, 55)
        await send(usage=81)  # Low
        await send(usage=81)  # Medium
        await send(guide=False)
        self.assertEqual(self.dial.page, "choices")
        self.assertFalse(self.peer.writes)
        await send(usage=40)
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM])
        self.assertEqual(self.dial.page, "home")
        await self.tap(233, 55)
        await send(usage=82)
        await send(usage=41)
        self.assertEqual(self.dial.page, "home")
        self.assertEqual(len(self.peer.writes), 1)

    async def test_view_only_picker_keeps_current_value_and_exit(self):
        menus = self.dial.settings["pages"]["menus"]
        next(m for m in menus if m["source"] == "compression")["row"] = "none"
        await self.bind_picker()
        for physical in (True, False):
            opened = await self.tap(233, 55, physical=physical)
            labels = {cmd[4]: cmd[2] for cmd in opened if cmd[0] == "text"}
            self.assertEqual(labels["Current"], labels["Off"])
            await self.tap(233, labels["Medium"], physical=physical)
            self.assertEqual(self.dial.page, "choices")
            await self.tap(233, 411, physical=physical)
            self.assertEqual(self.dial.page, "home")
        self.assertEqual(self.peer.writes, [])

    async def test_picker_panel_and_webmin(self):
        await self.bind_picker()
        frames = []
        for physical in (True, False):
            opened = await self.tap(233, 55, physical=physical)
            self.assertEqual(self.dial.page, "choices")
            labels = {cmd[4]: cmd[2] for cmd in opened if cmd[0] == "text"}
            self.assertEqual(labels["Current"], labels["Off"])
            self.assertIn("Auto", labels)
            wheel = await self.gesture("turn -1", physical)
            moved = await self.gesture("touch 233 290 233 267", physical)
            self.assertEqual([cmd[5:] for cmd in moved if cmd[0] == "list"], [[43, 60]])
            frames.append((opened, wheel, moved, await self.dial.panel()))
            await self.tap(233, 411, physical=physical)
            self.assertEqual(self.dial.page, "home")
        self.assertEqual(frames[0], frames[1])
        self.assertEqual(self.peer.writes, [])
        self.assertIsNone(self.dial.check_at)
        self.assertEqual(self.log(), "")

        # Use the same Medium control via the scrolled list and the fixed Right button.
        await self.tap(233, 55)
        await self.gesture("turn -3", False)
        await self.tap(233, 203, physical=True)
        self.assertEqual(self.dial.page, "home")
        self.assertIn("Medium confirmed", self.log())
        await self.tap()
        self.assertIn("Medium already set", self.log())
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM])

        # Only the first 20 pixels of Auto are visible after one detent.
        await self.tap(233, 55, physical=True)
        await self.gesture("turn -1", True)
        await self.tap(233, 342)
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM, AUTO])
        reopened = await self.tap(233, 55)
        self.assertEqual(self.dial.row, 1)
        labels = {cmd[4]: cmd[2] for cmd in reopened if cmd[0] == "text"}
        self.assertEqual(labels["Current"], labels["Auto"])

    async def test_picker_tracks_readings_and_invalidates_stale_taps(self):
        await self.bind_picker()
        await self.tap(233, 55)
        await self.gesture("turn -1", True)
        self.peer.compression = "2"
        frame = await self.refresh()
        labels = {cmd[4]: cmd[2] for cmd in frame["commands"] if cmd[0] == "text"}
        self.assertEqual(labels["Current"], labels["Medium"])
        self.assertAlmostEqual(self.dial.row, 1 / 3)
        self.peer.source = "BD"
        self.assertEqual((await self.refresh())["page"], "home")
        stale = {"version": frame["version"], "gesture": "touch 233 123 233 123"}
        self.assertEqual((await self.room.input(stale, False)).status, 409)

        await self.tap(233, 55)
        self.peer.loudness = "0"
        self.assertEqual((await self.refresh())["page"], "home")
        await self.tap(233, 55)
        self.assertEqual(self.dial.page, "home")
        self.peer.loudness = "1"
        await self.refresh()
        await self.tap(233, 55)
        self.peer.codec = "DTS-HD MA"
        self.assertEqual((await self.refresh())["page"], "home")
        dts = await self.tap(233, 55)
        self.assertEqual(self.dial.page, "choices")
        self.assertNotIn("Auto", [cmd[4] for cmd in dts if cmd[0] == "text"])
        self.assertEqual([cmd[5:] for cmd in dts if cmd[0] == "list"], [[0, 0]])
        await self.gesture("turn -3", True)
        self.assertEqual(self.peer.writes, [])

    def log(self):
        return "\n".join(self.dial.current["output"])

    async def test_lost_reply_and_capabilities(self):
        self.peer.lost_reply = True
        await self.tap(physical=True)
        await self.tap()
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM])
        self.assertIn("Reply lost", self.log())
        self.assertIn("Medium confirmed", self.log())
        self.assertIn("Medium already set", self.log())
        self.assertIsNone(self.dial.check_at)
        self.peer.lost_reply = False
        for field, value, reason in (
            ("diagnostics", False, "No data"),
            ("codec", "PCM", "PCM"),
            ("mode", "Pure Direct", "Mode"),
            ("loudness", "0", "LM off"),
            ("codec", "DTS-HD MA", "No Auto"),
        ):
            old = getattr(self.peer, field)
            setattr(self.peer, field, value)
            frame = await self.refresh()
            self.assertIn(reason, [cmd[4] for cmd in frame["commands"] if cmd[0] == "text"])
            await self.tap(233, 55)
            self.assertEqual(len(self.peer.writes), 1)
            setattr(self.peer, field, old)
        self.peer.codec, self.peer.loudness = "DTS-HD MA", ""
        await self.refresh()
        await self.tap(55)
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM, OFF])
        self.assertIn("Off confirmed", self.log())

    async def test_late_change_and_newer_tap(self):
        self.peer.stuck = True
        await self.tap()
        self.peer.compression = "2"
        await asyncio.wait_for(self.room.retry_task, 8)
        self.assertIn("Medium confirmed", self.log())
        self.assertEqual(len(self.peer.writes), 1)

        # A newer Off tap is satisfied by the observed state. Never replay Medium.
        self.peer.compression = "0"
        await self.refresh()
        await self.tap()
        await self.tap(55)
        await asyncio.wait_for(self.room.retry_task, 8)
        self.assertIn("New target", self.log())
        self.assertIn("Off already set", self.log())
        self.assertEqual(len(self.peer.writes), 2)

        # Change the decoder between the last background poll and a new tap.
        self.peer.codec = "PCM"
        await self.tap()
        self.assertEqual(len(self.peer.writes), 2)
        self.assertIn("Receiver changed", self.log())

    async def test_wifi_loss_during_compression_stops_the_readback(self):
        receive = controls.receiver

        async def disconnect(*args):
            reply = await receive(*args)
            await self.room.monitor.check(None)
            return reply

        with patch.object(controls, "receiver", side_effect=disconnect) as command:
            await self.tap()
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM])
        self.assertEqual(command.await_count, 1)
        self.assertNotIn("denon", self.room.devices.last)
        self.assertIsNone(self.dial.check_at)

    async def test_retry_budget_and_source_guard(self):
        self.peer.stuck = True
        await self.tap()
        await asyncio.wait_for(self.room.retry_task, 8)
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM, MEDIUM])
        self.assertGreaterEqual(self.peer.writes[1][1] - self.peer.writes[0][1], 2)
        self.assertIn("Retry 1/1", self.log())
        self.assertIn("Medium timed out", self.log())
        await self.tap()
        self.peer.source = "BD"  # Cached MPLAY is still shown. Recheck before retry.
        await asyncio.wait_for(self.room.retry_task, 8)
        self.assertEqual(len(self.peer.writes), 3)
        self.assertIn("cancelled", self.log())
        self.assertIsNone(self.dial.check_at)
