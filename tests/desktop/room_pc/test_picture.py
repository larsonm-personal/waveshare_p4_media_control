"""The live room may only read the current, already paired webOS session."""

import asyncio
import json
import time
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from aiowebostv import WebOsClient
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.errors import Problem
from modules.lg_webos import Session


class PictureTests(RoomTest):
    async def asyncSetUp(self):
        self.room = app.Room(self.profile, load=False)
        self.room.monitor.wifi = WIFI
        self.room.wifi_checked = time.monotonic()
        self.tv = WebOsClient("private-host", "private-key")
        self.tv.tv_info.system = {"modelName": "SampleTV", "serialNumber": "private-serial"}
        self.tv.tv_state.channels = []
        await self.tv.set_power_state({"state": "Active"})
        await self.tv.set_current_app_state("hdmi.app")
        await self.tv.set_inputs_state([{"appId": "hdmi.app", "id": "HDMI3", "label": "private-name"}])
        self.enterContext(patch.object(self.tv, "is_connected", return_value=True))
        self.request = self.enterContext(
            patch.object(
                self.tv,
                "request",
                return_value={
                    "returnValue": True,
                    "settings": {
                        "backlight": "50",
                        "brightness": 10,
                        "energySaving": "off",
                        "extra": "private-setting",
                    },
                },
            )
        )
        self.devices = self.room.devices
        self.devices.tv = Session(self.tv)
        self.devices.last["denon"] = Sample(
            {
                "on": True,
                "input": "BD",
                "signal": {"hdmi_in": "1080p", "hdmi_out": "2160p", "other": "private-field"},
            }
        )

    async def read(self, **data):
        request = SimpleNamespace(
            method="POST",
            secure=True,
            cookies={},
            match_info={"action": "picture"},
            json=AsyncMock(return_value=data),
        )
        return await self.room.api(request)

    async def test_no_client_commands_or_automatic_reads(self):
        self.room.state(False)
        self.assertEqual((await self.read(group="motion", key="setSystemSettings")).status, 400)
        with self.assertRaises(Problem):
            await self.read(group="arbitrary")
        self.room.wifi_checked = 0
        self.assertEqual((await self.read(group="brightness")).status, 409)
        self.room.wifi_checked = time.monotonic()
        await self.tv.set_power_state({"state": "Screen Off"})
        with self.assertRaises(Problem):
            await self.read(group="brightness")
        self.devices.tv = None
        with self.assertRaises(Problem):
            await self.read(group="motion")
        self.request.assert_not_called()

    async def test_context_and_independent_readback(self):
        before = self.room.state(False)
        result = await self.read(group="brightness")
        self.assertNotIn("private", result.text)
        report = json.loads(result.body)
        self.assertEqual(report["tv"], {"model": "SampleTV", "input": "HDMI3", "app": "hdmi.app"})
        self.assertEqual(report["receiver"], {"input": "BD", "hdmi_in": "1080p", "hdmi_out": "2160p"})
        self.assertEqual(report["settings"]["backlight"], {"value": "50"})
        self.request.return_value["settings"]["backlight"] = 45
        self.assertEqual(
            json.loads((await self.read(group="brightness")).body)["settings"]["backlight"], {"value": 45}
        )
        self.assertEqual(before, self.room.state(False))

    async def test_source_change_during_read_discards_result(self):
        started, release = asyncio.Event(), asyncio.Event()

        async def delayed(*_args):
            started.set()
            await release.wait()
            return {"returnValue": True, "settings": {}}

        self.request.side_effect = delayed
        pending = asyncio.create_task(self.read(group="upscaling"))
        await asyncio.wait_for(started.wait(), 1)
        self.assertFalse(self.room.devices.locks["denon"].locked())
        with self.assertRaises(Problem):
            await self.read(group="motion")
        await self.tv.set_current_app_state("movie.app")
        release.set()
        with self.assertRaisesRegex(Problem, "source changed"):
            await pending
