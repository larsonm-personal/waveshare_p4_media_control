"""In-memory Android TV Remote peer shared by client and firmware tests."""

import asyncio
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock, patch

from androidtvremote2.remote import Feature
from androidtvremote2.remotemessage_pb2 import RemoteMessage


class AndroidTVPeer:
    player_host = "player.invalid"

    async def asyncSetUp(self):
        self.started = asyncio.Event()
        self.folder = Path(self.enterContext(TemporaryDirectory()))
        self.transport = Mock(spec=asyncio.Transport)
        self.transport.is_closing.return_value = False
        self.connect = self.enterContext(
            patch.object(asyncio.get_running_loop(), "create_connection", side_effect=self.open_link)
        )
        self.initial_app = "example.video"
        self.initial_power = True
        self.keys = []
        self.key_sent = asyncio.Event()
        self.transport.write.side_effect = self.capture_key

    def capture_key(self, payload):
        # The pinned client writes a short length prefix and then the message.
        if len(payload) == 1:
            return
        msg = RemoteMessage.FromString(payload)
        if msg.HasField("remote_key_inject"):
            key = msg.remote_key_inject
            self.keys.append((key.key_code, key.direction))
            self.key_sent.set()

    async def open_link(self, factory, host, _port, **_kwargs):
        self.assertEqual(host, self.player_host)
        self.protocol = factory()
        self.protocol.connection_made(self.transport)
        msg = RemoteMessage()
        config = msg.remote_configure
        config.code1 = int(Feature.IME | Feature.KEY | Feature.POWER | Feature.APP_LINK)
        config.device_info.vendor = "Example"
        config.device_info.model = "Player"
        self.send(msg)
        if self.initial_app:
            self.app(self.initial_app)
        if self.initial_power is None:
            self.protocol.connection_lost(None)
        else:
            self.power(self.initial_power)
        self.started.set()
        return self.transport, self.protocol

    def send(self, msg):
        # All fixture messages fit a single length byte.
        data = msg.SerializeToString()
        self.assertLess(len(data), 128)
        self.protocol.data_received(bytes([len(data)]) + data)

    def app(self, value):
        msg = RemoteMessage()
        msg.remote_ime_key_inject.app_info.app_package = value
        self.send(msg)

    def power(self, value):
        msg = RemoteMessage()
        msg.remote_start.started = value
        self.send(msg)
