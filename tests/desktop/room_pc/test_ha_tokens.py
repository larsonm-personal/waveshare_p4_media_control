"""Use the same new-account payloads as the P4 Webmin and USB tests."""

import json
from unittest.mock import patch

from room_fixture import SWITCHES, WIFI, RoomTest

from desktop.room_pc.equipment import devices
from desktop.room_pc.errors import Problem, SettingsError
from desktop.room_pc.paths import ROOT
from desktop.room_pc.storage.credentials import unseal
from desktop.room_pc.storage.usb_files import private_updates

ORIGIN = "https://192.168.1.5:8123"
BLANK_WIFI = {"ssid": "", "password": ""}
ACCOUNT = {"origin": ORIGIN, "switches": {}}


class TokenTests(RoomTest):
    async def test_webmin_and_usb(self):
        equipment = devices.Equipment(self.profile)
        cases = ROOT / "modules/ha_client/tests/token_cases.json"
        for case in json.loads(cases.read_text(encoding="ascii")):
            token = case["token"] * case.get("repeat", 1)
            form = {"origin": ORIGIN, "token": token}
            with (
                self.subTest(case=case),
                patch.object(devices, "read_entities", return_value=SWITCHES) as read,
            ):
                if not case["valid"]:
                    with self.assertRaises(Problem):
                        await equipment.find_switches(form, WIFI)
                    read.assert_not_called()
                    self.assertIsNone(equipment.candidate)
                    with self.assertRaises(SettingsError):
                        private_updates({}, ACCOUNT, BLANK_WIFI, token)
                    continue
                await equipment.find_switches(form, WIFI)
                read.assert_awaited_once_with(ORIGIN, token)
                self.assertEqual(unseal(equipment.candidate.sealed_token, "ha/" + ORIGIN), token)
                saved = private_updates({}, ACCOUNT, BLANK_WIFI, token)
                self.assertEqual(unseal(saved["home_assistant"]["token"], "ha/" + ORIGIN), token)

    def test_usb_reuse_is_bound_to_the_original_https_server(self):
        saved = private_updates({}, ACCOUNT, BLANK_WIFI, "plain:fixture")
        self.assertEqual(unseal(saved["home_assistant"]["token"], "ha/" + ORIGIN), "fixture")
        self.assertEqual(private_updates(saved, ACCOUNT, BLANK_WIFI, ""), {})
        for origin, token in (
            ("https://192.168.1.6:8123", ""),
            ("http://192.168.1.5:8123", "new"),
            (ORIGIN + "/api", "new"),
            (ORIGIN, "plain:"),
        ):
            with self.subTest(origin=origin), self.assertRaises(SettingsError):
                private_updates(saved, ACCOUNT | {"origin": origin}, BLANK_WIFI, token)
