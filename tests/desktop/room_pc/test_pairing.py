import json
import secrets
from unittest.mock import Mock, patch

from aiowebostv import WebOsClient, WebOsTvPairError
from room_fixture import ORIGIN, SWITCHES, WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.addresses import check_origin
from desktop.room_pc.equipment import devices
from desktop.room_pc.equipment.devices import Equipment
from desktop.room_pc.errors import Problem, Unauthorized
from desktop.room_pc.storage.credentials import unseal
from desktop.room_pc.storage.profile import Profile
from modules import android_tv


class PairingTests(RoomTest):
    async def test_shield_pairing_commits_only_after_approval(self):
        equipment = Equipment(self.profile)
        host = "192.168.1.4"
        key = secrets.token_urlsafe(32)

        attempt = Mock(spec=android_tv.Pairing)
        attempt.finish.return_value = android_tv.Credentials("fixture", key)
        with patch.object(android_tv, "begin_pairing", return_value=attempt):
            await equipment.pairing.begin(host, WIFI, "phone")
            with self.assertRaises(Problem):
                await equipment.link("shield", {"host": host, "code": "123ABC"}, WIFI, "tablet")
            self.assertNotIn("shield", self.profile.data)
            await equipment.link("shield", {"host": host, "code": "123ABC"}, WIFI, "phone")
            saved = Profile(self.path)
            self.assertEqual(unseal(saved.data["shield"]["key"], "shield/" + host), key)
            self.assertNotIn(key, saved.file.read_text())
            self.assertNotIn("certificate", saved.public()["shield"])
            await equipment.pairing.begin(host, WIFI)
            attempt.finish.side_effect = ValueError("declined")
            with self.assertRaises(Problem):
                await equipment.link("shield", {"host": host, "code": "BADBAD"}, WIFI)
            self.assertIsNone(equipment.pairing.pending)
            self.assertEqual(Profile(self.path).data, saved.data)

    async def test_late_tv_approval_after_end_pairing(self):
        equipment = Equipment(self.profile)

        def expired():
            raise Problem("Pairing session ended.")

        with (
            patch.object(devices, "pair_tv", return_value=({"model": "TV"}, "test key")),
            self.assertRaisesRegex(Problem, "ended"),
        ):
            await equipment.link("tv", {"host": "192.168.1.3"}, WIFI, "phone", expired)
        self.assertNotIn("tv", self.profile.data)

    async def test_webmin_switch_setup_is_local_and_session_bound(self):
        equipment = Equipment(self.profile)
        origin = "http://192.168.1.5:8123"
        form = {"origin": origin, "token": "fixture", "allow_http": True}
        assignment = {"origin": origin, "switches": {"sub_a": "switch.a", "sub_b": "switch.b"}}
        with patch.object(devices, "read_entities", return_value=SWITCHES) as reader:
            for change in [{"allow_http": False}, {"origin": ORIGIN}, {"origin": "https://192.168.2.5"}]:
                with self.assertRaises(Problem):
                    await equipment.find_switches(form | change, WIFI, "phone")
            reader.assert_not_awaited()
            await equipment.find_switches(form, WIFI, "phone")
            for other in (None, "tablet"):
                with self.assertRaises(Problem):
                    await equipment.assign(assignment, other)
            self.assertNotIn("home_assistant", self.profile.data)
            await equipment.assign(assignment, "phone")
            reader.return_value = {"switch.a": {"state": "on"}}
            await equipment.find_switches(form, WIFI, "phone")
            await equipment.assign({"origin": origin, "switches": {"sub_a": "", "sub_b": "keep"}}, "phone")
            self.assertEqual(equipment.assignments(origin), {"sub_b": "switch.b"})
            reader.reset_mock()
            with self.assertRaises(Problem):
                await equipment.find_switches(form | {"token": ""}, WIFI, "phone")
            reader.assert_not_awaited()
            await equipment.find_switches(form | {"token": ""}, WIFI)
            reader.assert_awaited_once_with(origin, "fixture")

    async def test_switch_links_and_pairing(self):
        equipment = Equipment(self.profile)
        token = secrets.token_urlsafe(32)
        key = secrets.token_urlsafe(32)

        async def approve(client):
            self.assertIsNone(client.client_key)
            client.client_key = key
            await client.set_power_state({"state": "Active"})
            return True

        with patch.object(WebOsClient, "connect", approve):
            await equipment.link("tv", {"host": "192.168.1.3"}, WIFI)
        with (
            patch.object(WebOsClient, "connect", side_effect=WebOsTvPairError),
            self.assertRaises(Unauthorized),
        ):
            await equipment.link("tv", {"host": "192.168.1.4"}, WIFI)

        form = {"origin": ORIGIN, "token": token}
        assignment = {"origin": ORIGIN, "switches": {"sub_a": "switch.a", "sub_b": "switch.b"}}
        with patch.object(devices, "read_entities", return_value=SWITCHES) as reader:
            await equipment.find_switches(form, WIFI)
            self.assertNotIn("home_assistant", self.profile.data)
            for bad in ("switch.a", "switch.unknown"):
                with self.assertRaises(Problem):
                    await equipment.assign(
                        {"origin": ORIGIN, "switches": {"sub_a": "switch.a", "sub_b": bad}}
                    )
            await equipment.assign(assignment)
            self.assertEqual(reader.await_args.args[2], ["switch.a", "switch.b"])
            with self.assertRaises(Problem):
                await equipment.find_switches({"origin": "https://other.example.test", "token": ""}, WIFI)
            self.assertEqual(reader.await_count, 2)
        with (
            patch.object(devices, "read_entities", side_effect=Unauthorized("denied")),
            self.assertRaises(Problem),
        ):
            await equipment.find_switches({"origin": ORIGIN, "token": "bad"}, WIFI)
        restored = Profile(self.path)
        for private in (key, token):
            self.assertNotIn(private, restored.file.read_text())
            self.assertNotIn(private, json.dumps(restored.public()))
        self.assertEqual(unseal(restored.data["tv"]["key"], "lg/192.168.1.3"), key)
        with self.assertRaises(OSError):
            unseal(restored.data["tv"]["key"], "lg/192.168.1.4")
        self.assertEqual(unseal(restored.data["home_assistant"]["token"], "ha/" + ORIGIN), token)
        self.assertEqual(equipment.observed(), {"tvOn": True, "outlets": {"sub_a": False, "sub_b": True}})
        with patch.object(devices, "read_tv", side_effect=Problem("unavailable")):
            await equipment.refresh("tv", WIFI)
        self.assertNotIn("tvOn", equipment.observed())

    async def test_device_limits(self):
        for url in (
            "https://user@ha.local",
            "https://ha.local/path",
            "https://ha:65536",
            "http://other.local",
            "http://192.168.2.3",
            "http://127.0.0.1",
        ):
            with self.assertRaises(Problem):
                check_origin(url, WIFI.network, True)
        url = "http://192.168.1.3:8123"
        with self.assertRaises(Problem):
            check_origin(url, WIFI.network)
        self.assertEqual(check_origin(url, WIFI.network, True), url)
        self.assertTrue(WIFI.accepts("192.168.1.99"))
        self.assertFalse(WIFI.accepts("192.168.2.2"))
        self.assertFalse(WIFI.accepts("::1"))
        with patch.object(app, "wifi_now", return_value=WIFI):
            self.profile.set("wifi", "another network")
            with self.assertRaises(Problem):
                await app.Room(self.profile).wifi()
