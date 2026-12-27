import json
import unittest
from dataclasses import replace
from itertools import pairwise
from unittest.mock import AsyncMock

from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.storage.profile import Profile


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

    @unittest.skipUnless(IMAGE.exists(), "Build the live ESP32-P4 firmware first")
    async def test_network_layout_preview_reboot_and_back(self):
        room = app.Room(self.profile)
        self.addAsyncCleanup(room.dial.board.close)
        menu = json.loads((await room.buttons()).body)
        pages = menu["pages"]
        network = pages["network"]
        network["regions"]["back"] = {"center": [48, 148], "size": [144, 44]}
        network["captions"].update(title="Connection", back="Done", disabled="Sharing off")
        network["readouts"].update(signal=[65, -125, 26], ssid=[10, -97, 160])
        pages["settings"]["list"]["title"] = "Options"
        draft = {"revision": menu["revision"], "draft": json.dumps(pages)}

        async def preview():
            response = await room.buttons({**draft, "action": "preview"})
            self.assertEqual(response.status, 200, response.text)
            return json.loads(response.body)["Network"][0]

        startup = await preview()
        self.assertTrue(any(c[0] == "text" and c[4] == "Checking connection..." for c in startup))
        # The editor can preview fresh readings before the dial ever leaves Home.
        room.dial.network = room.lan.dial_status(WIFI)
        self.assertTrue(any(c[0] == "text" and c[4] == "IP  " + WIFI.ip for c in await preview()))
        self.assertEqual(room.dial.page, "home")
        self.assertEqual((await room.buttons({**draft, "action": "apply"})).status, 200)
        await room.dial.board.close()

        room = app.Room(Profile(self.path))
        dial = room.dial
        self.addAsyncCleanup(dial.board.close)
        room.dispatch = AsyncMock(side_effect=AssertionError("Network info is read-only"))
        saved = json.loads((await room.buttons()).body)
        self.assertEqual(saved["pages"], pages)
        draft["revision"] = saved["revision"]

        async def send(**event):
            frame = await dial.frame(room.devices.readings())
            result = await room.input(dict(version=frame["version"], **event), True)
            self.assertEqual(result.status, 200)
            return json.loads(result.body)["dial"]

        await send(page="settings")
        await send(gesture="touch 233 405 233 55")
        opened = await send(gesture="touch 233 323 233 323")
        self.assertEqual(opened["commands"], startup)
        self.assertTrue(any(c[0] == "text" and c[1:3] == [281, 381] and "Done" in c[4] for c in startup))
        pixels = await dial.panel()

        async def check(station, expected):
            nonlocal pixels
            dial.network = room.lan.dial_status(station)
            commands = await preview()
            self.assertEqual((await dial.frame({}))["commands"], commands)
            self.assertIn(expected, [c[4] for c in commands if c[0] == "text"])
            panel = await dial.panel()
            self.assertNotEqual(panel, pixels)
            pixels = panel
            return commands

        await check(None, "Disconnected")
        off = await check(replace(WIFI, ssid="W" * 32), "Sharing off")
        ssid = next(c for c in off if c[:4] == ["text", 243, 136, 160])
        self.assertTrue(ssid[4].endswith("..."))
        self.assertFalse(any(c[0] == "box" and c[3] == 5 for c in off))
        room.lan.site = AsyncMock()
        room.lan.wifi = replace(WIFI, bars=2)
        await room.lan.check(room.lan.wifi)
        connected = await check(room.lan.wifi, room.lan.status()["url"])
        bars = [c for c in connected if c[0] == "box" and c[3] == 5]
        self.assertEqual([c[1] for c in bars], [285, 292, 299, 306])
        self.assertTrue(all(c[2] + c[4] == 117 for c in bars))

        await send(gesture="touch 233 411 233 411")
        self.assertEqual(dial.page, "network")
        await send(gesture="touch 281 381 281 381")
        self.assertEqual(dial.page, "settings")
        await send(gesture="touch 233 411 233 411")
        self.assertEqual(dial.page, "scenes")
        pages["network"] = saved["defaults"]["network"]
        restored = await room.buttons({**draft, "action": "apply", "draft": json.dumps(pages)})
        self.assertEqual(restored.status, 200)
        self.assertEqual(json.loads((await room.buttons()).body)["pages"], pages)
