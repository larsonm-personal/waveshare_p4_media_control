"""Real installed artwork and P4 routing, with only local device peers."""

import json
import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from aiohttp import web
from aiohttp.test_utils import TestServer
from denon_peer import DISC, DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import controls, home_assistant
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.storage import handsets
from desktop.room_pc.storage.usb_files import UsbFiles


@unittest.skipUnless(IMAGE.is_file(), "Build the live P4 first")
class HandsetTests(RoomTest):
    async def asyncSetUp(self):
        self.calls = []
        server_app = web.Application()
        server_app.router.add_post("/api/services/{service}/send_command", self.send)
        server = TestServer(server_app)
        await server.start_server()
        self.addAsyncCleanup(server.close)
        self.enterContext(
            patch.object(home_assistant, "saved_access", return_value=(str(server.make_url("/")), "fixture"))
        )
        self.profile.set("tv", {"host": "192.168.1.7"})
        self.peer = DenonPeer()
        self.host = await self.peer.serve(self)
        self.profile.set("denon", {"host": "192.168.1.9", "model": self.peer.model})
        self.enterContext(patch.object(controls, "address", return_value=self.host))
        drive = UsbFiles(self.profile)
        choices = drive.settings["remotes"]
        choices["tv"].update(
            mode="ip_first",
            ir={
                "destination": "remote.room",
                "device": "LG",
                "commands": {"home": "Home", "guide": "Guide", "heart": "Custom"},
            },
            overrides={"heart": {"action": {"action": "remote.ir"}}},
        )
        choices["disc"] = {
            "profile": "panasonic-n2qayb001206",
            "revision": 1,
            "mode": "ir_only",
            "ir": {"destination": "infrared.closet", "device": "disc", "commands": {"play": "play"}},
        }
        drive.write("remotes", choices)
        self.room = app.Room(self.profile)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.room.active_wifi = lambda: WIFI
        self.profile.data["home_assistant"] = {"origin": "http://fixture.invalid"}
        self.devices = self.room.devices
        self.dial = self.room.dial
        self.revision = handsets.revision(self.dial)
        self.tv = SimpleNamespace(available_keys=("home",), press=AsyncMock(return_value=True))
        self.devices.tv = self.tv

    async def send(self, request):
        self.calls.append((request.match_info["service"], await request.json()))
        return web.json_response([])

    async def tap(self, role, button, **other):
        choice = self.dial.settings["remotes"][role]
        path = self.dial.handsets / choice["profile"] / "profile.jsonc"
        profile = json.loads(
            "\n".join(line for line in path.read_text().splitlines() if not line.strip().startswith("//"))
        )
        points = next(key["polygon"] for key in profile["buttons"] if key["id"] == button)
        x, y = (sum(axis) / len(axis) for axis in zip(*points, strict=True))
        self.devices.last["tv"] = Sample({"on": True})
        shown = await self.dial.frame(self.devices.readings())
        result = await self.room.input(
            {
                "handset": role,
                "revision": self.revision,
                "x": x,
                "y": y,
                "version": shown["version"],
                **other,
            },
            False,
        )
        if result.status != 200:
            return result.status
        data = json.loads(result.body)
        self.assertIn(data["message"], str(data["dial"]["output"]))
        return data["message"]

    async def test_choose_once_and_never_repeat_after_lost_reply(self):
        self.assertEqual(await self.tap("tv", "home", api_keys=[], key="power"), "API sent")
        self.tv.press.assert_awaited_once_with("home")
        self.tv.press.side_effect = TimeoutError
        self.assertEqual(await self.tap("tv", "home"), "API uncertain")
        self.assertEqual(self.calls, [])
        self.assertEqual(await self.tap("tv", "guide"), "IR sent")
        self.assertEqual(
            self.calls, [("remote", {"entity_id": "remote.room", "device": "LG", "command": "Guide"})]
        )
        self.devices.tv = None
        self.assertEqual(await self.tap("tv", "home"), "IR sent")
        self.assertEqual(self.calls[-1][1]["command"], "Home")
        self.assertEqual(await self.tap("tv", "up"), "No IR command")
        self.assertEqual(await self.tap("tv", "power"), "Key disabled")
        self.assertEqual(await self.tap("tv", "home", revision="stale"), 409)
        self.assertEqual(len(self.calls), 2)
        self.assertEqual(await self.tap("tv", "heart"), "IR sent")
        self.assertEqual(self.calls[-1][1]["command"], "Custom")

    async def test_two_destinations_and_ip_only(self):
        self.assertEqual(await self.tap("disc", "play"), "IR sent")
        self.assertEqual(
            self.calls, [("puck_ir", {"entity_id": "infrared.closet", "device": "disc", "command": "play"})]
        )
        self.assertEqual(await self.tap("shield", "home"), "API unavailable")
        self.assertEqual(len(self.calls), 1)

    async def test_receiver_limit_and_direct_input(self):
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        self.assertEqual(await self.tap("receiver", "volume_up"), "Check volume limit")
        self.assertEqual(self.peer.writes, [])
        self.assertEqual(await self.tap("receiver", "bluray"), "API sent")
        self.assertEqual([path for path, _ in self.peer.writes], [DISC])
        self.assertEqual(self.calls, [])
