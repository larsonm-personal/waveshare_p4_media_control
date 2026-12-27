"""Use the installed client's state handling. No TV, LAN or saved key needed."""

import io
import json
from contextlib import redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import IsolatedAsyncioTestCase
from unittest.mock import patch

from aiowebostv import WebOsClient, WebOsTvConnectionError, WebOsTvPairError
from lg_webos import Session
from lg_webos.cli import observe, save_pairing


class LGTest(IsolatedAsyncioTestCase):
    async def test_manual_source_changes(self):
        tv = WebOsClient("tv.invalid", "example-key")
        session = Session(tv)
        tv.tv_state.channels = []  # No channel-list subscription during this test.
        await tv.set_power_state({"state": "Active"})
        await tv.set_inputs_state([{"appId": "external.av", "id": "HDMI3", "label": "AVR"}])
        await tv.set_apps_state({"launchPoints": [{"id": "app.example", "title": "Movies"}]})
        await tv.set_current_app_state("external.av")
        self.assertEqual((session.snapshot().input_id, session.snapshot().input_label), ("HDMI3", "AVR"))

        await tv.set_current_app_state("app.example")
        self.assertEqual(session.snapshot().app_title, "Movies")
        self.assertIsNone(session.snapshot().input_id)
        await tv.set_power_state({"state": "Active Standby"})
        self.assertEqual(session.snapshot().power, "Active Standby")
        self.assertIsNone(session.snapshot().app_id)

    async def test_pair_and_reuse_key(self):
        keys = []

        async def connect(tv):
            keys.append(tv.client_key)
            tv.client_key = "sample-key"
            tv.tv_info.system = {"modelName": "Sample TV", "serialNumber": "private-serial"}
            return True

        with (
            TemporaryDirectory() as folder,
            patch.object(WebOsClient, "connect", connect),
            patch.object(WebOsClient, "is_connected", return_value=True),
        ):
            path = Path(folder) / "tv.local.json"
            with self.assertRaises(ValueError):
                await observe(path, watch=False)
            output = io.StringIO()
            with redirect_stdout(output):
                await save_pairing("tv.invalid", path)
                await observe(path, watch=False)
            self.assertEqual(keys, [None, "sample-key"])
            report = output.getvalue()
            self.assertEqual(json.loads(report)["model"], "Sample TV")
            self.assertIsNone(json.loads(report)["power"])
            self.assertNotIn("sample-key", report)
            self.assertNotIn("private-serial", report)

    async def test_failed_pair_or_read_keeps_saved_key(self):
        with TemporaryDirectory() as folder, patch.object(WebOsClient, "connect") as connect:
            path = Path(folder) / "tv.local.json"
            saved = json.dumps({"host": "tv.invalid", "client_key": "previous"})
            path.write_text(saved, encoding="utf-8")
            connect.side_effect = WebOsTvPairError()
            with self.assertRaises(WebOsTvPairError):
                await save_pairing("tv.invalid", path)
            connect.side_effect = WebOsTvConnectionError()
            with self.assertRaises(WebOsTvConnectionError):
                await observe(path, watch=False)
            self.assertEqual(path.read_text(encoding="utf-8"), saved)

    async def test_watch_only_prints_changes_and_stops_on_disconnect(self):
        with TemporaryDirectory() as folder:
            path = Path(folder) / "tv.local.json"
            path.write_text('{"host":"tv.invalid","client_key":"example"}', encoding="utf-8")
            tv = WebOsClient("tv.invalid", "example")
            await tv.set_power_state({"state": "Active"})
            output = io.StringIO()
            with (
                patch("lg_webos.lg_tv.WebOsClient", return_value=tv),
                patch.object(tv, "connect", return_value=True),
                patch.object(tv, "is_connected", side_effect=[True, True, True, False]),
                patch("lg_webos.cli.asyncio.sleep", return_value=None),
                redirect_stdout(output),
                self.assertRaises(WebOsTvConnectionError),
            ):
                await observe(path, watch=True)
            self.assertEqual(json.loads(output.getvalue())["power"], "Active")
