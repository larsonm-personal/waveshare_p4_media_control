import json
import unittest
from dataclasses import replace
from itertools import pairwise
from unittest.mock import AsyncMock

from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator.p4 import IMAGE


class NetworkInfoTests(RoomTest):
    async def test_network_hints_without_sharing(self):
        room = app.Room(self.profile)
        info = room.lan.dial_status(WIFI)
        self.assertEqual(info["ip"], WIFI.ip)
        self.assertNotIn("bars", info)
        self.assertNotIn("webmin", info)
        self.assertIn("Share", info["hint"])
        self.assertIsNone(room.lan.site)

    @unittest.skipUnless(IMAGE.exists(), "Build the live ESP32-P4 firmware first")
    async def test_network_on_the_dial(self):
        room = app.Room(self.profile)
        dial = room.dial
        self.addAsyncCleanup(dial.board.close)
        room.dispatch = AsyncMock(side_effect=AssertionError("Network info is read-only"))
        room.lan.site = AsyncMock()
        wifi = replace(WIFI, bars=4)
        room.lan.wifi = wifi

        async def sample(station):
            await room.lan.check(station)
            dial.network = room.lan.dial_status(station)
            return await dial.frame({})

        async def send(**event):
            frame = await dial.frame(room.devices.readings())
            result = await room.input(dict(version=frame["version"], **event), False)
            self.assertEqual(result.status, 200)
            return json.loads(result.body)["dial"]

        def labels(frame):
            return [cmd[4] for cmd in frame["commands"] if cmd[0] == "text"]

        def bars(frame):
            return [cmd for cmd in frame["commands"] if cmd[0] == "box" and cmd[3] == 5]

        def position(frame):
            return next(cmd[5:] for cmd in frame["commands"] if cmd[0] == "list")

        await sample(wifi)
        await send(page="settings")
        menu = await send(gesture="touch 233 405 233 55")
        self.assertIn("Network info", labels(menu))
        info = await send(gesture="touch 233 323 233 323")
        self.assertEqual(dial.page, "network")
        lines = labels(info)
        self.assertIn(wifi.ssid, lines)
        self.assertIn("IP  " + wifi.ip, lines)
        self.assertIn("Wi-Fi", lines)
        full = bars(info)
        self.assertEqual(len(full), 4)
        self.assertEqual(len({bar[2] + bar[4] for bar in full}), 1)  # Shared baseline.
        self.assertTrue(all(a[1] < b[1] and a[4] < b[4] for a, b in pairwise(full)))
        self.assertEqual(len({bar[6] for bar in full}), 1)
        self.assertIn(room.lan.status()["url"], lines)
        builds = [line for line in lines if line.startswith("Build ")]
        self.assertEqual(len(builds), 1)
        self.assertRegex(
            builds[0], r"^Build \d{4}-\d\d-\d\d  \|  (?:#(?:\d+|\?)  \|  [0-9a-f]{8,}\+?|Git unavailable)$"
        )

        weaker = await sample(replace(wifi, bars=1))
        self.assertTrue(room.lan.active)
        self.assertNotEqual(info["version"], weaker["version"])
        empty = bars(await sample(replace(wifi, bars=0)))
        self.assertEqual(len(empty), 4)
        self.assertNotEqual(empty[0][6], full[0][6])
        self.assertEqual(bars(weaker), full[:1] + empty[1:])
        self.assertFalse(bars(await sample(WIFI)))  # No signal reading.
        offline = await sample(None)
        self.assertFalse(room.lan.active)
        self.assertFalse(bars(offline))
        self.assertIn("Disconnected", labels(offline))
        self.assertIn("Connect to Wi-Fi first", labels(offline))
        self.assertNotIn(wifi.ip, " ".join(labels(offline)))
        await send(gesture="turn -1")
        back = await send(gesture="touch 233 411 233 411")
        self.assertEqual(dial.page, "settings")
        self.assertEqual(position(menu), position(back))
        await send(follow=False)
        await send(gesture="touch 233 323 233 323")
        self.assertEqual(dial.page, "network")
        await send(usage=0x29)  # Escape still works with player forwarding off.
        self.assertEqual(dial.page, "settings")
