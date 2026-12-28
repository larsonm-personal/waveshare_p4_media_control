"""Exercise the public client from a parent project with only the LG dependencies."""

import asyncio
from types import SimpleNamespace
from unittest import IsolatedAsyncioTestCase
from unittest.mock import ANY, AsyncMock, patch

import lg_webos
from aiohttp import web
from aiohttp.test_utils import TestServer
from aiowebostv import WebOsClient, WebOsTvPairError


class RemoteTests(IsolatedAsyncioTestCase):
    async def test_cc_button_is_not_an_explicit_subtitle_setting(self):
        client = WebOsClient("tv.invalid", "saved")
        client.tv_state.channels = []
        await client.set_power_state({"state": "Active"})
        client.input_connection = SimpleNamespace(send_str=AsyncMock())
        with patch.object(client, "is_connected", return_value=True):
            tv = lg_webos.Session(client)
            for action in ("subtitles_on", "subtitles_off", "cc"):
                self.assertNotIn(action, tv.available_keys)
                self.assertFalse(await tv.press(action))
            client.input_connection.send_str.assert_not_awaited()
            self.assertTrue(await tv.press("tv_cc"))
            client.input_connection.send_str.assert_awaited_once_with("type:button\nname:CC\n\n")

    async def test_wheel_motion_is_separate_from_buttons(self):
        client = WebOsClient("tv.invalid", "saved")
        client.tv_state.channels = []
        await client.set_power_state({"state": "Active"})
        send = AsyncMock()
        client.input_connection = SimpleNamespace(send_str=send)
        with patch.object(client, "is_connected", return_value=True):
            tv = lg_webos.Session(client)
            for key in (
                "wheel_up",
                "wheel_down",
                "up",
                "select",
                "info",
                "exit",
                "play",
                "pause",
                "stop",
                "rewind",
                "forward",
            ):
                self.assertIn(key, tv.available_keys)
                self.assertTrue(await tv.press(key))
            self.assertFalse(await tv.press("wheel_up\nname:POWER"))
            await client.set_power_state({"state": "Active Standby"})
            self.assertFalse(await tv.press("wheel_down"))
            self.assertEqual(tv.available_keys, ())
        buttons = ("UP", "ENTER", "INFO", "EXIT", "PLAY", "PAUSE", "STOP", "REWIND", "FASTFORWARD")
        self.assertEqual(
            [c.args[0] for c in send.await_args_list],
            ["type:scroll\ndx:0\ndy:-1\n\n", "type:scroll\ndx:0\ndy:1\n\n"]
            + [f"type:button\nname:{button}\n\n" for button in buttons],
        )

    async def test_select_input_waits_for_a_matching_report(self):
        client = WebOsClient("tv.invalid", "saved")
        client.tv_state.channels = []
        await client.set_power_state({"state": "Active"})
        await client.set_inputs_state(
            [
                {"appId": "external.one", "id": "HDMI1", "label": "Player"},
                {"appId": "external.two", "id": "HDMI_2", "label": "Player"},
                {"appId": "missing.id", "label": "Other"},
            ]
        )
        await client.set_current_app_state("external.one")
        with (
            patch.object(client, "is_connected", return_value=True),
            patch.object(client, "request", return_value={"returnValue": True}) as request,
        ):
            tv = lg_webos.Session(client)
            self.assertEqual(tv.inputs, {"HDMI1": "Player", "HDMI_2": "Player"})
            self.assertEqual(await tv.select_input("Player"), "unavailable")
            self.assertEqual(await tv.select_input("HDMI1"), "unchanged")
            request.assert_not_awaited()

            change = asyncio.create_task(tv.select_input("HDMI_2"))
            await asyncio.sleep(0)
            request.assert_awaited_once_with("tv/switchInput", {"inputId": "HDMI_2"})
            self.assertFalse(change.done(), "A successful reply alone does not confirm the input")
            await client.set_current_app_state("external.two")
            self.assertEqual(await change, "confirmed")
            await client.set_power_state({"state": "Active Standby"})
            self.assertEqual(tv.inputs, {})
            self.assertEqual(await tv.select_input("HDMI1"), "unavailable")
            request.assert_awaited_once()

    async def test_one_subscription_for_readings_controls_and_picture(self):
        client = WebOsClient("tv.invalid", "saved")
        client.tv_state.channels = []
        await client.set_power_state({"state": "Active"})
        await client.set_inputs_state([{"appId": "hdmi.app", "id": "HDMI2", "label": "Player"}])
        await client.set_current_app_state("hdmi.app")
        client.input_connection = SimpleNamespace(send_str=AsyncMock())

        with (
            patch("lg_webos.lg_tv.WebOsClient", return_value=client) as create,
            patch.object(client, "connect", return_value=True) as connect,
            patch.object(client, "is_connected", return_value=True),
            patch.object(client, "disconnect") as close,
            patch.object(
                client, "request", return_value={"returnValue": True, "settings": {"pictureMode": "cinema"}}
            ),
        ):
            async with lg_webos.session("tv.invalid", "saved") as tv:
                self.assertEqual(tv.snapshot().input_label, "Player")
                self.assertTrue(
                    {"channel_up", "guide", "settings", "red", "9", "home_hub"} <= set(tv.available_keys)
                )
                self.assertNotIn("volume_up", tv.available_keys)
                self.assertTrue(await tv.press("select"))
                self.assertFalse(await tv.press("power"))
                report = await tv.picture("motion")
                self.assertEqual(report.source["input"], "HDMI2")
                self.assertEqual(report.settings["pictureMode"], {"value": "cinema"})

                async def change_app(*_args):
                    await client.set_current_app_state("movie.app")
                    return {"returnValue": True, "settings": {}}

                client.request.side_effect = change_app
                with self.assertRaisesRegex(lg_webos.PictureError, "source changed"):
                    await tv.picture("motion")

                await client.set_power_state({"state": "Active Standby"})
                self.assertFalse(tv.snapshot().on)
                self.assertIsNone(tv.snapshot().app_id)
                self.assertFalse(await tv.press("select"))
                with self.assertRaises(lg_webos.PictureError):
                    await tv.picture("motion")
                client.input_connection.send_str.assert_awaited_once_with("type:button\nname:ENTER\n\n")

        create.assert_called_once_with("tv.invalid", "saved", client_session=ANY)
        connect.assert_awaited_once()
        close.assert_awaited_once()

    async def test_name_precedes_the_approval_prompt(self):
        messages = []

        async def television(request):
            socket = web.WebSocketResponse()
            await socket.prepare(request)
            for reply in (
                {"type": "hello"},
                {"type": "response", "payload": {"returnValue": True}},
                {"type": "response", "payload": {"pairingType": "PROMPT"}},
            ):
                messages.append(await socket.receive_json())
                await socket.send_json(reply)
            await socket.send_json({"type": "error", "error": "Declined"})
            return socket

        app = web.Application()
        app.router.add_get("/", television)
        async with TestServer(app) as server:

            async def local_socket(client):
                return await client.client_session.ws_connect(server.make_url("/"))

            with (
                patch.object(WebOsClient, "_create_main_ws", local_socket),
                self.assertRaises(WebOsTvPairError),
            ):
                await lg_webos.pair("tv.invalid")

        hello, system, register = messages
        self.assertEqual(hello["type"], "hello")
        self.assertEqual(hello["payload"], {"appName": "Media Puck", "deviceModel": "Media Puck"})
        self.assertEqual(system["payload"], {})
        self.assertEqual(register, WebOsClient("tv.invalid").registration_msg())

    async def test_only_explicit_pairing_obtains_a_candidate(self):
        async def approve(client):
            self.assertIsNone(client.client_key)
            client.client_key = "new-key"
            client.tv_info.system = {"modelName": "Test TV"}
            return True

        with patch.object(WebOsClient, "connect", approve), patch.object(WebOsClient, "disconnect") as close:
            with self.assertRaises(ValueError):
                async with lg_webos.session("tv.invalid", " "):
                    self.fail("Expected a saved key")
            close.assert_not_called()
            candidate = await lg_webos.pair("tv.invalid")
            self.assertEqual(candidate.client_key, "new-key")
            self.assertEqual(candidate.reading.model, "Test TV")
            self.assertNotIn(candidate.client_key, repr(candidate))
            close.assert_awaited_once()

    async def test_cancel_during_approval_closes_connection(self):
        started = asyncio.Event()

        async def waiting():
            started.set()
            await asyncio.Future()

        with (
            patch.object(WebOsClient, "connect", side_effect=waiting),
            patch.object(WebOsClient, "disconnect") as close,
        ):
            pending = asyncio.create_task(lg_webos.pair("tv.invalid"))
            await asyncio.wait_for(started.wait(), 1)
            pending.cancel()
            with self.assertRaises(asyncio.CancelledError):
                await pending
            close.assert_awaited_once()
