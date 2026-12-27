"""Pair in the normal P4 room, using its touch panel and Webmin gestures."""

import asyncio
import json
import time
import unittest
from unittest.mock import AsyncMock, patch

from room_fixture import WIFI, RoomTest

from desktop.room_pc.app import Room
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import devices, discovery
from desktop.room_pc.storage.profile import Profile

AVR = {"device": "denon", "name": "AVR-X3900H", "model": "AVR-X3900H", "host": "192.168.1.12"}
TV = {"device": "tv", "name": "LG webOS", "host": "192.168.1.20"}


@unittest.skipUnless(IMAGE.is_file(), "Build the live P4 firmware first")
class DialPairingTests(RoomTest):
    async def asyncSetUp(self):
        self.room = Room(self.profile)
        self.room.wifi = AsyncMock(return_value=WIFI)
        self.room.start_live = AsyncMock()
        self.dial = self.room.dial
        self.addAsyncCleanup(self.room.close_watch, None)
        await self.dial.frame({})

    def labels(self):
        return [cmd[4] for cmd in self.dial.current["commands"] if cmd[0] == "text"]

    async def event(self, owner=None, **event):
        frame = await self.dial.frame(self.room.devices.readings())
        response = await self.room.input({"version": frame["version"], **event}, owner is None, owner)
        self.assertEqual(response.status, 200, response.body[:100])
        return json.loads(response.body)

    async def tap(self, row, owner=None):
        y = 411 if row == 4 else 143 + row * 60
        return await self.event(owner, gesture=f"touch 233 {y} 233 {y}")

    async def test_panel_search_review_and_save_without_a_mode_change(self):
        board = self.dial.board.process
        await self.event(page="settings")
        for _ in range(2):
            await self.event(gesture="turn -6")
        self.assertIn("Pair equipment", self.labels())
        await self.tap(3)
        self.assertEqual(self.dial.page, "pairing")
        self.assertIn("LG TV", self.labels())
        with (
            patch.object(discovery, "scan", return_value=([AVR], [])) as scan,
            patch.object(devices, "receiver", return_value={"model": AVR["model"], "on": False}) as verify,
        ):
            await self.tap(0)
            await self.room.dial_pairing.task
            scan.assert_awaited_once_with(WIFI, "denon")
            self.assertIn(AVR["name"], self.labels())
            await self.tap(0)
            self.assertIn("Verify and save", self.labels())
            verify.assert_not_called()
            await self.tap(1)
            await self.room.dial_pairing.task
            verify.assert_awaited_once_with(AVR["host"], AVR["model"])
        self.assertIn("Connection saved", self.labels())
        self.assertEqual(Profile(self.path).data["denon"]["host"], AVR["host"])
        self.assertIs(self.dial.board.process, board)
        await self.tap(4)
        await self.tap(4)
        self.assertEqual(self.dial.page, "settings")
        self.assertIn("Pair equipment", self.labels())

    async def test_repeated_scan_and_reordered_identical_models(self):
        await self.event(page="pairing")
        other = {**AVR, "host": "192.168.1.13"}
        with (
            patch.object(discovery, "scan", return_value=([AVR, other], [])),
            patch.object(devices, "receiver", return_value={"model": AVR["model"], "on": False}) as verify,
        ):
            await self.tap(0)
            await self.room.dial_pairing.task
            frame = self.dial.current
            await self.tap(4)
            await self.tap(0)
            await self.room.dial_pairing.task
            # Identical pixels, new search. A release from the old frame must not select anything.
            self.assertEqual(self.dial.current["commands"], frame["commands"])
            old = {"version": frame["version"], "gesture": "touch 233 143 233 143"}
            self.assertEqual((await self.room.input(old, True)).status, 409)
            await self.tap(1)
            self.assertIn("IP ending in .13", self.labels())
            pairing = self.room.dial_pairing
            pairing.results = dict(reversed(list(pairing.results.items())))
            verify.assert_not_called()
            await self.tap(1)
            await pairing.task
            verify.assert_awaited_once_with(other["host"], other["model"])

    async def test_move_pairing_to_top_and_close_from_empty_scan(self):
        menu = json.loads((await self.room.buttons()).body)
        pages = menu["pages"]
        pages["settings"]["sections"] = ["pairing.open", "display.rows"]
        pairing = next(item for item in pages["menus"] if item["source"] == "pairing")
        pairing["back"] = "menu.close"
        form = {"revision": menu["revision"], "action": "apply", "draft": json.dumps(pages)}
        response = await self.room.buttons(form)
        self.assertEqual(response.status, 200, response.text)
        self.dial = self.room.dial
        await self.event(page="settings")
        await self.tap(0)
        self.assertEqual(self.dial.page, "pairing")
        with patch.object(discovery, "scan", return_value=([], [])):
            await self.tap(0)
            await self.room.dial_pairing.task
        self.assertIn("No devices found", self.labels())
        self.assertTrue(any(label.endswith("Close") for label in self.labels()))
        await self.tap(4)
        self.assertEqual(self.dial.page, "settings")
        self.assertIsNone(self.room.dial_pairing.task)

    async def test_webmin_tv_cancel_and_text_entry(self):
        lan = self.room.lan
        lan.site = object()
        lan.wifi = WIFI
        lan.checked_at = time.monotonic()
        lan.sessions["phone"] = lan.checked_at + 60
        await self.event("phone", page="pairing")
        event = {"gesture": "touch 233 203 233 203", "version": self.dial.current["version"]}
        self.assertEqual((await self.room.input(event, False, "phone")).status, 403)
        lan.pairing_owner = "phone"
        started = asyncio.Event()

        async def waiting(_host):
            started.set()
            try:
                await asyncio.Future()
            except asyncio.CancelledError:
                return {"model": "late reply"}, "do not save"

        with (
            patch.object(discovery, "scan", return_value=([TV], [])),
            patch.object(devices, "pair_tv", waiting),
        ):
            await self.tap(1, "phone")
            await self.room.dial_pairing.task
            await self.tap(0, "phone")
            await self.tap(1, "phone")
            await asyncio.wait_for(started.wait(), 2)
            self.assertIn("Approve on the TV", self.labels())
            pending = self.room.dial_pairing.task
            await self.tap(4, "phone")
            await asyncio.gather(pending, return_exceptions=True)
            self.assertNotIn("tv", self.profile.data)

        with (
            patch.object(discovery, "scan", return_value=([TV], [])),
            patch.object(devices, "pair_tv", return_value=({"model": "webOS"}, "test key")) as tv,
        ):
            await self.tap(1, "phone")
            await self.room.dial_pairing.task
            await self.tap(0, "phone")
            tv.assert_not_called()
            await self.tap(1, "phone")
            await self.room.dial_pairing.task
            tv.assert_awaited_once_with(TV["host"])
            self.assertEqual(Profile(self.path).data["tv"]["host"], TV["host"])
            self.assertIn("Connection saved", self.labels())
            await self.tap(4, "phone")

        for row, device in [(2, "shield"), (3, "home_assistant")]:
            response = await self.tap(row, "phone")
            self.assertEqual(response["setupDevice"], device)
            status = await self.room.live_state(False, owner="phone")
            self.assertNotIn("setupDevice", json.loads(status.body))
        await self.event("phone", page="home")
        self.assertEqual(self.dial.page, "home")
