"""A second remote using only the importable client and an in-memory device."""

import asyncio
from contextlib import aclosing
from unittest import IsolatedAsyncioTestCase
from unittest.mock import patch

import android_tv
from androidtvremote2 import AndroidTVRemote
from androidtvremote2.remotemessage_pb2 import RemoteDirection, RemoteKeyCode
from peer import AndroidTVPeer


class RemoteTests(AndroidTVPeer, IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        await super().asyncSetUp()
        # Keep the real certificate generator and remote protocol. Simulate TV approval.
        self.start = self.enterContext(patch.object(AndroidTVRemote, "async_start_pairing"))
        self.approve = self.enterContext(patch.object(AndroidTVRemote, "async_finish_pairing"))
        self.enterContext(patch("tempfile.tempdir", str(self.folder)))

    def assert_no_files(self):
        self.assertEqual(list(self.folder.iterdir()), [])

    async def test_cancelled_prompt_cannot_approve_a_new_connection(self):
        old = await android_tv.begin_pairing(self.player_host)
        old.cancel()
        self.assert_no_files()
        current = await android_tv.begin_pairing(self.player_host)
        with self.assertRaises(ValueError):
            await old.finish("123ABC")
        self.approve.assert_not_awaited()
        self.assertFalse(self.keys)
        await current.finish(" abc123 ")
        self.approve.assert_awaited_once_with("ABC123")
        self.assert_no_files()
        with self.assertRaises(ValueError):
            await current.finish("ABC123")
        self.approve.assert_awaited_once()

    async def test_unreachable_device_and_rejected_code_leave_no_files(self):
        self.start.side_effect = android_tv.CannotConnect()
        with self.assertRaises(android_tv.CannotConnect):
            await android_tv.begin_pairing(self.player_host)
        self.assert_no_files()

        self.start.side_effect = None
        self.approve.side_effect = android_tv.InvalidAuth()
        attempt = await android_tv.begin_pairing(self.player_host)
        with self.assertRaises(android_tv.InvalidAuth):
            await attempt.finish("AB1234")
        self.assert_no_files()

    async def test_cancellation_during_approval_removes_the_files(self):
        started = asyncio.Event()

        async def wait_for_tv(_code):
            started.set()
            await asyncio.Future()

        self.approve.side_effect = wait_for_tv
        attempt = await android_tv.begin_pairing(self.player_host)
        async with asyncio.timeout(3):
            task = asyncio.create_task(attempt.finish("AB1234"))
            await started.wait()
            task.cancel()
            with self.assertRaises(asyncio.CancelledError):
                await task
        self.assert_no_files()

    async def test_captions_is_a_single_toggle_and_cannot_set_subtitles(self):
        attempt = await android_tv.begin_pairing(self.player_host)
        credentials = await attempt.finish("123ABC")
        async with android_tv.session(self.player_host, credentials) as device:
            shown = device.revision
            for action in ("subtitles_on", "subtitles_off", "captions"):
                self.assertEqual(
                    android_tv.press(device, shown, action, send=True), android_tv.KeyResult.UNAVAILABLE
                )
            self.assertEqual(android_tv.press(device, shown, "captions_toggle"), android_tv.KeyResult.PREVIEW)
            self.assertFalse(self.keys)
            android_tv.press(device, shown, "captions_toggle", send=True)
            self.power(False)
            self.power(True)
            for action in ("captions_toggle", "app_menu"):
                self.assertEqual(
                    android_tv.press(device, device.revision, action, send=True),
                    android_tv.KeyResult.UNAVAILABLE,
                )
            self.assertEqual(self.keys, [(RemoteKeyCode.KEYCODE_CAPTIONS, RemoteDirection.SHORT)])

    async def test_observe_press_and_preview_wake(self):
        attempt = await android_tv.begin_pairing(self.player_host, name="Example Remote")
        credentials = await attempt.finish("123ABC")
        self.assertNotIn("PRIVATE KEY", repr(credentials))
        self.assert_no_files()
        async with aclosing(android_tv.readings(self.player_host, credentials)) as reports:
            self.assertEqual((await anext(reports)).app_id, self.initial_app)
        async with android_tv.session(self.player_host, credentials) as device:
            self.assert_no_files()
            shown = device.revision
            self.app("example.other")
            self.assertEqual(
                android_tv.press(device, shown, "select", send=True), android_tv.KeyResult.CHANGED
            )
            fresh = device.revision
            self.assertEqual(
                android_tv.press(device, fresh, "select", send=True), android_tv.KeyResult.SUBMITTED
            )
            for key in ("forward", "rewind"):
                self.assertEqual(
                    android_tv.press(device, fresh, key, send=True), android_tv.KeyResult.SUBMITTED
                )
        async with android_tv.session(self.player_host, credentials) as reopened:
            self.app("example.other")
            self.assertEqual(
                android_tv.press(reopened, fresh, "select", send=True), android_tv.KeyResult.CHANGED
            )
        self.initial_power = False
        self.assertEqual(await android_tv.wake(self.player_host, credentials), android_tv.WakeResult.PREVIEW)
        self.assertEqual(
            self.keys,
            [
                (RemoteKeyCode.Value("KEYCODE_" + name), RemoteDirection.SHORT)
                for name in ("DPAD_CENTER", "MEDIA_FAST_FORWARD", "MEDIA_REWIND")
            ],
        )
        self.assert_no_files()
