"""A new temporary profile for each host integration test."""

import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.network import Wifi
from desktop.room_pc.storage.profile import Profile

WIFI = Wifi("home", "192.168.1.2", 24, 1, "Public")
ORIGIN = "https://ha.example.test:8123"
SWITCHES = {"switch.a": {"state": "off"}, "switch.b": {"state": "on"}}


async def reconnect_wifi(room, **readings):
    """Rejoin the same network. Hold background polling so the test owns the first readings."""
    await room.monitor.check(None)
    with patch.object(room, "wifi", return_value=replace(WIFI)), patch.object(room.monitor, "poll"):
        await room.start_live()
    room.devices.last.update({name: Sample(value) for name, value in readings.items()})


class RoomTest(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name)
        self.profile = Profile(self.path)
