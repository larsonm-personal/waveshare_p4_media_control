"""Exercise the installed Android TV client with an in-memory device."""

import asyncio
import io
import json
from contextlib import aclosing, redirect_stdout
from unittest import IsolatedAsyncioTestCase
from unittest.mock import patch

from android_tv import KeyResult, Reading, WakeResult, press, readings, session, wake
from android_tv.cli import load_pairing, pair, run
from androidtvremote2 import AndroidTVRemote, ConnectionClosed, InvalidAuth
from androidtvremote2.remotemessage_pb2 import RemoteDirection, RemoteKeyCode, RemoteMessage
from peer import AndroidTVPeer


class AndroidTVTest(AndroidTVPeer, IsolatedAsyncioTestCase):
    async def saved_device(self):
        with (
            patch.object(AndroidTVRemote, "async_start_pairing"),
            patch.object(AndroidTVRemote, "async_finish_pairing"),
            patch("android_tv.cli.getpass", return_value="12ABCD"),
        ):
            await pair(self.player_host, self.folder)
        self.device = load_pairing(self.folder)

    async def test_pairing_is_explicit_and_failure_preserves_saved_device(self):
        with (
            patch.object(AndroidTVRemote, "async_start_pairing") as start,
            patch.object(AndroidTVRemote, "async_finish_pairing") as finish,
            patch("android_tv.cli.getpass", return_value="12ABCD"),
        ):
            with self.assertRaises(FileNotFoundError):
                await run("status", None, self.folder)
            start.assert_not_awaited()
            await pair("player.invalid", self.folder)
            finish.assert_awaited_once_with("12ABCD")
            original = load_pairing(self.folder)
            finish.side_effect = InvalidAuth()
            with self.assertRaises(InvalidAuth):
                await pair("other.invalid", self.folder)
            self.assertEqual(load_pairing(self.folder), original)
            self.connect.assert_not_called()

    async def test_status_uses_saved_credentials_and_only_reports_selected_fields(self):
        await self.saved_device()
        output = io.StringIO()
        with redirect_stdout(output):
            await run("status", None, self.folder)
        self.assertEqual(
            json.loads(output.getvalue()),
            {"manufacturer": "Example", "model": "Player", "is_on": True, "app_id": "example.video"},
        )
        # The client negotiates features. No button, playback or text messages.
        frames = b"".join(call.args[0] for call in self.transport.write.call_args_list)
        self.assertEqual(frames[0], len(frames) - 1)
        self.assertTrue(RemoteMessage.FromString(frames[1:]).HasField("remote_configure"))
        self.transport.close.assert_called_once()

    async def test_late_app_report(self):
        await self.saved_device()
        self.initial_app = None
        async with aclosing(readings(*self.device)) as stream:
            pending = asyncio.create_task(anext(stream))
            async with asyncio.timeout(3):
                await self.started.wait()
                self.app("example.music")
                self.assertEqual((await pending).app_id, "example.music")

    async def test_watch_standby_wake_and_disconnect(self):
        await self.saved_device()
        async with asyncio.timeout(3), aclosing(readings(*self.device, watch=True)) as stream:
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

    async def test_remote_has_short_keys_and_a_silent_preview(self):
        await self.saved_device()
        keys = [
            "up",
            "down",
            "left",
            "right",
            "select",
            "back",
            "home",
            "toggle",
            "play",
            "pause",
            "previous",
            "next",
        ]
        expected = [
            "DPAD_UP",
            "DPAD_DOWN",
            "DPAD_LEFT",
            "DPAD_RIGHT",
            "DPAD_CENTER",
            "BACK",
            "HOME",
            "MEDIA_PLAY_PAUSE",
            "MEDIA_PLAY",
            "MEDIA_PAUSE",
            "MEDIA_PREVIOUS",
            "MEDIA_NEXT",
        ]
        async with session(*self.device) as state:
            revision = state.revision
            for action in keys:
                self.assertEqual(press(state, revision, action), KeyResult.PREVIEW)
            for action in ["power", "WAKEUP", "volume_up", "text:hello"]:
                self.assertEqual(press(state, revision, action, send=True), KeyResult.UNAVAILABLE)
            self.assertFalse(self.keys)
            for action in keys:
                self.assertEqual(press(state, revision, action, send=True), KeyResult.SUBMITTED)
        self.assertEqual(
            self.keys, [(RemoteKeyCode.Value("KEYCODE_" + name), RemoteDirection.SHORT) for name in expected]
        )
        self.connect.assert_awaited_once()

    async def test_remote_drops_old_taps_on_app_power_or_connection_change(self):
        await self.saved_device()
        async with session(*self.device) as state:
            original = state.revision
            self.app("example.video")
            self.assertEqual(state.revision, original)
            self.app("example.other")
            self.app("example.video")
            self.assertEqual(press(state, original, "toggle", send=True), KeyResult.CHANGED)
            self.power(False)
            self.assertEqual(press(state, state.revision, "home", send=True), KeyResult.UNAVAILABLE)
            self.power(True)
            self.assertEqual(press(state, state.revision, "next", send=True), KeyResult.UNAVAILABLE)
            self.assertFalse(self.keys)
            press(state, state.revision, "right", send=True)
            self.protocol.connection_lost(None)
            await asyncio.sleep(0)
            with self.assertRaises(ConnectionClosed):
                press(state, state.revision, "select", send=True)
        self.assertEqual(self.keys, [(RemoteKeyCode.KEYCODE_DPAD_RIGHT, RemoteDirection.SHORT)])
        self.connect.assert_awaited_once()

    async def test_preview_already_on_and_missing_power_send_no_key(self):
        await self.saved_device()
        self.initial_power = False
        self.assertEqual(await wake(*self.device), WakeResult.PREVIEW)
        self.initial_power = True
        self.assertEqual(await wake(*self.device, send=True), WakeResult.ALREADY_ON)
        self.initial_power = None
        with self.assertRaises(ConnectionClosed):
            await wake(*self.device, send=True)
        self.assertEqual(self.keys, [])

    async def test_cli_preview_wake_and_repeat_while_awake(self):
        await self.saved_device()
        self.initial_power = False
        output = io.StringIO()
        with redirect_stdout(output):
            self.assertEqual(await run("wake", None, self.folder), 0)
        self.assertIn("wake --send", output.getvalue())
        self.assertFalse(self.keys)

        async with asyncio.timeout(3):
            with redirect_stdout(output):
                request = asyncio.create_task(run("wake", None, self.folder, send=True))
                await self.key_sent.wait()
                self.power(True)
                self.assertEqual(await request, 0)
        self.assertIn(WakeResult.CONFIRMED.value, output.getvalue())

        # The repeat and status each open a fresh connection to the saved player.
        self.initial_power = True
        with redirect_stdout(output):
            self.assertEqual(await run("wake", None, self.folder, send=True), 0)
        self.assertIn(WakeResult.ALREADY_ON.value, output.getvalue())
        status = io.StringIO()
        with redirect_stdout(status):
            self.assertEqual(await run("status", None, self.folder), 0)
        self.assertEqual(json.loads(status.getvalue())["app_id"], self.initial_app)
        self.assertEqual(self.keys, [(RemoteKeyCode.KEYCODE_WAKEUP, RemoteDirection.SHORT)])

    async def test_one_short_wake_requires_a_new_on_report(self):
        await self.saved_device()
        self.initial_power = False
        async with asyncio.timeout(3):
            task = asyncio.create_task(wake(*self.device, send=True))
            await self.key_sent.wait()
            self.app("example.other")
            self.power(False)
            await asyncio.sleep(0)
            self.assertFalse(task.done())
            self.power(True)
            self.assertEqual(await task, WakeResult.CONFIRMED)
        self.assertEqual(self.keys, [(RemoteKeyCode.KEYCODE_WAKEUP, RemoteDirection.SHORT)])
        self.transport.close.assert_called_once()

    async def test_wake_timeout_does_not_retry(self):
        await self.saved_device()
        self.initial_power = False
        result = await wake(*self.device, send=True, confirmation_timeout=0)
        self.assertEqual(result, WakeResult.UNCONFIRMED)
        self.assertEqual(len(self.keys), 1)
        self.connect.assert_awaited_once()

    async def test_lost_link_after_wake_is_unconfirmed(self):
        await self.saved_device()
        self.initial_power = False
        async with asyncio.timeout(3):
            task = asyncio.create_task(wake(*self.device, send=True))
            await self.key_sent.wait()
            self.protocol.connection_lost(None)
            self.assertEqual(await task, WakeResult.UNCONFIRMED)
        self.assertEqual(len(self.keys), 1)
        self.connect.assert_awaited_once()
