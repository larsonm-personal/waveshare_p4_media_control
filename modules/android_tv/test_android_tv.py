"""Exercise the installed Android TV client with an in-memory device."""

import asyncio
import io
import json
from contextlib import aclosing, redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import IsolatedAsyncioTestCase
from unittest.mock import Mock, patch

from androidtvremote2 import AndroidTVRemote, ConnectionClosed, InvalidAuth
from androidtvremote2.remote import Feature
from androidtvremote2.remotemessage_pb2 import RemoteDirection, RemoteKeyCode, RemoteMessage

from android_tv import Reading, client, pair, readings, run
from wake import Result, wake


class AndroidTVTest(IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.started = asyncio.Event()
        self.folder = Path(self.enterContext(TemporaryDirectory()))
        self.transport = Mock(spec=asyncio.Transport)
        self.transport.is_closing.return_value = False
        self.connect = self.enterContext(patch.object(
            asyncio.get_running_loop(), "create_connection", side_effect=self.open_link
        ))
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

    async def open_link(self, factory, host, port, **kwargs):
        self.assertEqual(host, "player.invalid")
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

    async def saved_device(self):
        await client("player.invalid", self.folder).async_generate_cert_if_missing()
        (self.folder / "host.txt").write_text("player.invalid", encoding="utf-8")

    async def test_pairing_is_explicit_and_failure_preserves_saved_device(self):
        with (
            patch.object(AndroidTVRemote, "async_start_pairing") as start,
            patch.object(AndroidTVRemote, "async_finish_pairing") as finish,
            patch("android_tv.getpass", return_value="12ABCD"),
        ):
            with self.assertRaises(FileNotFoundError):
                await run("status", None, self.folder)
            start.assert_not_awaited()
            await pair("player.invalid", self.folder)
            finish.assert_awaited_once_with("12ABCD")
            original = (self.folder / "client.crt").read_bytes()
            finish.side_effect = InvalidAuth()
            with self.assertRaises(InvalidAuth):
                await pair("other.invalid", self.folder)
            self.assertEqual((self.folder / "client.crt").read_bytes(), original)
            self.assertEqual((self.folder / "host.txt").read_text(), "player.invalid")
            self.connect.assert_not_called()

    async def test_status_uses_saved_credentials_and_only_reports_selected_fields(self):
        await self.saved_device()
        output = io.StringIO()
        with redirect_stdout(output):
            await run("status", None, self.folder)
        self.assertEqual(json.loads(output.getvalue()), {
            "manufacturer": "Example", "model": "Player", "is_on": True, "app_id": "example.video"
        })
        # The client negotiates features. No button, playback or text messages.
        frames = b"".join(call.args[0] for call in self.transport.write.call_args_list)
        self.assertEqual(frames[0], len(frames) - 1)
        self.assertTrue(RemoteMessage.FromString(frames[1:]).HasField("remote_configure"))
        self.transport.close.assert_called_once()

    async def test_late_app_report(self):
        await self.saved_device()
        self.initial_app = None
        async with aclosing(readings(self.folder)) as stream:
            pending = asyncio.create_task(anext(stream))
            async with asyncio.timeout(3):
                await self.started.wait()
                self.app("example.music")
                self.assertEqual((await pending).app_id, "example.music")

    async def test_watch_standby_wake_and_disconnect(self):
        await self.saved_device()
        async with asyncio.timeout(3), aclosing(readings(self.folder, watch=True)) as stream:
            self.assertEqual(await anext(stream), Reading("Example", "Player", True, "example.video"))
            self.app("example.video")
            pending = asyncio.create_task(anext(stream))
            await asyncio.sleep(0)
            self.assertFalse(pending.done())
            self.app("example.other")
            self.assertEqual((await pending).app_id, "example.other")
            self.power(False)
            self.app("retained.package")
            self.assertEqual(await anext(stream), Reading("Example", "Player", False, None))
            self.power(True)
            self.assertEqual(await anext(stream), Reading("Example", "Player", True, None))
            self.app("example.home")
            self.assertEqual((await anext(stream)).app_id, "example.home")
            self.protocol.connection_lost(None)
            with self.assertRaises(ConnectionClosed):
                await anext(stream)
        self.connect.assert_awaited_once()

    async def test_preview_already_on_and_missing_power_send_no_key(self):
        await self.saved_device()
        self.initial_power = False
        self.assertEqual(await wake(self.folder), Result.PREVIEW)
        self.initial_power = True
        self.assertEqual(await wake(self.folder, send=True), Result.ALREADY_ON)
        self.initial_power = None
        with self.assertRaises(ConnectionClosed):
            await wake(self.folder, send=True)
        self.assertEqual(self.keys, [])

    async def test_one_short_wake_requires_a_new_on_report(self):
        await self.saved_device()
        self.initial_power = False
        async with asyncio.timeout(3):
            task = asyncio.create_task(wake(self.folder, send=True))
            await self.key_sent.wait()
            self.app("example.other")
            self.power(False)
            await asyncio.sleep(0)
            self.assertFalse(task.done())
            self.power(True)
            self.assertEqual(await task, Result.CONFIRMED)
        self.assertEqual(self.keys, [(RemoteKeyCode.KEYCODE_WAKEUP, RemoteDirection.SHORT)])
        self.transport.close.assert_called_once()

    async def test_wake_timeout_does_not_retry(self):
        await self.saved_device()
        self.initial_power = False
        result = await wake(self.folder, send=True, timeout=0)
        self.assertEqual(result, Result.UNCONFIRMED)
        self.assertEqual(len(self.keys), 1)
        self.connect.assert_awaited_once()

    async def test_lost_link_after_wake_is_unconfirmed(self):
        await self.saved_device()
        self.initial_power = False
        async with asyncio.timeout(3):
            task = asyncio.create_task(wake(self.folder, send=True))
            await self.key_sent.wait()
            self.protocol.connection_lost(None)
            self.assertEqual(await task, Result.UNCONFIRMED)
        self.assertEqual(len(self.keys), 1)
        self.connect.assert_awaited_once()
