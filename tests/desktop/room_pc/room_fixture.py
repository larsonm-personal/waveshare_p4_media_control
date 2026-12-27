"""A new temporary profile for each host integration test."""

import tempfile
import unittest
from pathlib import Path

from desktop.room_pc.network import Wifi
from desktop.room_pc.storage.profile import Profile

WIFI = Wifi("home", "192.168.1.2", 24, 1, "Public")
ORIGIN = "https://ha.example.test:8123"
SWITCHES = {"switch.a": {"state": "off"}, "switch.b": {"state": "on"}}


class RoomTest(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name)
        self.profile = Profile(self.path)
