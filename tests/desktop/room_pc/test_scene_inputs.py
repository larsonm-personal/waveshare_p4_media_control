"""Check the actual Windows reader against a receiver with misleading input labels."""

import json
import time
import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch
from xml.etree import ElementTree as ET

from aiohttp import web
from denon_peer import DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.errors import Problem
from desktop.room_pc.paths import READER


class InputPeer(DenonPeer):
    def __init__(self):
        super().__init__()
        self.requests = []
        self.menu_available = True

    async def handle(self, request):
        self.requests.append((request.method, request.path_qs))
        if request.path == "/goform/Deviceinfo.xml":
            return web.Response(
                text=f"""<Device_Info><ModelName>{self.model}</ModelName>
                <DeviceZoneCapabilities><Zone><No>0</No></Zone><InputSource><List>
                <Source><FuncName>BD</FuncName><DefaultName>Blu-ray</DefaultName></Source>
                <Source><FuncName>Media Player</FuncName><DefaultName>Media Player</DefaultName></Source>
                <Source><FuncName>GAME1</FuncName><DefaultName>Game</DefaultName></Source>
                </List></InputSource></DeviceZoneCapabilities></Device_Info>"""
            )
        if request.path == "/goform/AppCommand.xml":
            query = ET.fromstring(await request.read())
            self.requests.extend(item.text for item in query)
            return web.Response(
                text="""<rx><cmd><functionrename>
                <list><name>Media Player</name><rename>Bluetooth</rename></list>
                <list><name>BD</name><rename>Disc &amp; TV</rename></list>
                </functionrename></cmd><cmd><functiondelete>
                <list><name>BD</name><use>1</use></list>
                <list><name>Media Player</name><use>0</use></list>
                </functiondelete></cmd></rx>"""
            )
        if self.menu_available and request.path_qs == "/ajax/inputs/get_config?type=3":
            return web.Response(
                text="""<SourceRename>
                <Source index="4"><Default>Media Player</Default><Rename>Bluetooth</Rename></Source>
                <Source index="6"><Default>Game</Default><Rename>Game</Rename></Source>
                <Source index="2"><Default>Blu-ray</Default><Rename>Disc &amp; TV</Rename></Source>
                </SourceRename>"""
            )
        if self.menu_available and request.path_qs == "/ajax/inputs/get_config?type=2":
            return web.Response(
                text="""<InputAssign>
                <Source index="2"><HDMI display="3">7</HDMI></Source>
                <Source index="6"><HDMI display="3">1</HDMI></Source>
                <Source index="4"><HDMI display="3">3</HDMI></Source>
                <SelectionList><HDMI><List>
                <Item index="1">-</Item><Item index="3">1</Item><Item index="7">5</Item>
                </List></HDMI></SelectionList></InputAssign>"""
            )
        raise web.HTTPNotFound


@unittest.skipUnless(READER.is_file(), "Build puck_receiver first")
class SceneInputsTests(RoomTest):
    async def asyncSetUp(self):
        self.peer = InputPeer()
        host = await self.peer.serve(self)
        self.address = self.enterContext(patch.object(app, "address", return_value=host))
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
                match_info={"action": "scene-inputs"},
                json=AsyncMock(return_value=body),
            )
        )

    async def test_compare_by_source_without_changing_the_room(self):
        drive = self.room.dial.drive
        scenes = drive.settings["scenes"]
        for scene, label in zip(scenes, ("Disc", "Stick", "Mobile", "Keep current"), strict=True):
            scene["label"] = label
        del scenes[0]["input"]
        scenes[0]["ensure"] = {"receiver.input": "BD"}
        scenes[2]["input"] = "Bluetooth"
        del scenes[3]["input"]
        drive.write("scenes", scenes)
        before = {p: p.read_bytes() for p in self.path.rglob("*") if p.is_file()}
        self.room.state(False)
        self.assertFalse(self.peer.requests)
        response = await self.read()
        self.assertEqual(response.status, 200)
        report = json.loads(response.text)
        self.assertNotIn("192.168.", response.text)
        self.address.assert_called_once_with("192.168.1.7", WIFI.network)
        disc, stick, mobile, keep = report["scenes"]
        self.assertEqual((disc["label"], disc["input"]), ("Disc", "Blu-ray"))
        self.assertEqual(disc["reported"]["label"], "Disc & TV")
        self.assertTrue(disc["reported"]["visible"])
        self.assertEqual(disc["reported"]["hdmi_port"], 5)
        self.assertEqual(stick["reported"]["hdmi_port"], 1)
        self.assertIs(stick["reported"]["visible"], False)
        self.assertEqual(stick["reported"]["label"], "Bluetooth")
        self.assertIsNone(mobile["reported"])
        self.assertIsNone(keep["input"])
        self.assertIsNone(keep["reported"])
        self.assertEqual(report["other"], [{"input": "Game", "source": "GAME1", "label": "", "hdmi_port": 0}])
        self.assertEqual(
            self.peer.requests,
            [
                ("GET", "/goform/Deviceinfo.xml"),
                ("POST", "/goform/AppCommand.xml"),
                "GetRenameSource",
                "GetDeletedSource",
                ("GET", "/ajax/inputs/get_config?type=3"),
                ("GET", "/ajax/inputs/get_config?type=2"),
            ],
        )
        self.assertFalse(self.room.devices.last)
        self.assertEqual({p: p.read_bytes() for p in self.path.rglob("*") if p.is_file()}, before)

    async def test_optional_menu_unavailable(self):
        self.peer.menu_available = False
        response = await self.read()
        self.assertEqual(response.status, 200)
        disc = json.loads(response.text)["scenes"][0]["reported"]
        self.assertEqual(disc["label"], "Disc & TV")
        self.assertNotIn("hdmi_port", disc)
        self.assertEqual(self.peer.requests[-1], ("GET", "/ajax/inputs/get_config?type=3"))

    async def test_requires_saved_model_and_active_watch(self):
        self.assertEqual((await self.read(host="192.168.1.9")).status, 400)
        self.room.monitor.wifi = None
        self.assertEqual((await self.read()).status, 409)
        self.assertFalse(self.peer.requests)
        self.room.monitor.wifi = WIFI
        self.peer.model = "Different AVR"
        with self.assertRaises(Problem):
            await self.read()
        self.assertEqual(self.peer.requests, [("GET", "/goform/Deviceinfo.xml")])

    async def test_discard_snapshot_when_receiver_forgotten(self):
        async def forget(*_):
            self.profile.data.pop("denon")
            return {"scenes": [], "other": []}

        with patch.object(app.denon, "scene_inputs", side_effect=forget):
            self.assertEqual((await self.read()).status, 409)
