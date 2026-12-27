"""Local discovery reports only matched addresses, even with incomplete replies."""

import json
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from room_fixture import WIFI, RoomTest

from desktop.room_pc import app, portal
from desktop.room_pc.equipment import discovery
from desktop.room_pc.errors import Problem


class DiscoveryTests(RoomTest):
    def setUp(self):
        super().setUp()
        self.room = app.Room(self.profile, load=False)
        self.room.wifi = AsyncMock(return_value=WIFI)

    async def discover(self, kind, owner=None):
        request = SimpleNamespace(
            method="POST",
            match_info={"action": "discover"},
            secure=bool(owner),
            cookies={portal.COOKIE: owner},
            json=AsyncMock(return_value={"device": kind}),
        )
        response = await self.room.api(request)
        self.assertEqual(response.status, 200)
        return json.loads(response.body)

    async def test_local_discovery(self):
        info = SimpleNamespace(
            name="Flat._home-assistant._tcp.local.",
            port=8123,
            properties={
                b"location_name": b"Living room",
                b"internal_url": b"http://homeassistant.local:8123",
                b"external_url": b"https://remote.example.org",
            },
            parsed_addresses=lambda _version: ["192.168.1.5", WIFI.ip, "192.168.1.255", "192.168.2.5"],
        )
        local = discovery.mdns_choices(WIFI, "home_assistant", info)
        self.assertEqual(
            local,
            [
                {
                    "device": "home_assistant",
                    "name": "Living room",
                    "host": "192.168.1.5",
                    "origin": "http://192.168.1.5:8123",
                }
            ],
        )
        info.properties = {b"base_url": b"https://remote.example.org"}
        self.assertEqual(
            discovery.mdns_choices(WIFI, "home_assistant", info)[0]["origin"], "https://192.168.1.5:8123"
        )
        with (
            patch.object(discovery, "mdns_scan", return_value=local * 2),
            patch.object(discovery, "ssdp_scan", side_effect=OSError) as ssdp,
        ):
            self.assertEqual(await discovery.scan(WIFI, "home_assistant"), (local, []))
            ssdp.assert_not_awaited()
            self.assertEqual(await discovery.scan(WIFI, "all"), (local, ["denon", "tv"]))

    async def test_duplicate_names_partial_scan_and_targeted_retry(self):
        self.profile.set("shield", {"host": "192.168.1.9", "key": "private"})
        self.profile.set("home_assistant", {"origin": "https://192.168.1.5:8123", "token": "private"})
        before = self.profile.file.read_bytes()
        info = SimpleNamespace(
            name="Living room._androidtvremote2._tcp.local.",
            port=6466,
            parsed_addresses=lambda _: ["192.168.1.9", "192.168.1.4", "192.168.1.9"],
        )
        tvs = discovery.mdns_choices(WIFI, "shield", info)
        ha = {"device": "home_assistant", "host": "192.168.1.5", "name": "Home"}
        http = {**ha, "origin": "http://192.168.1.5:8123"}
        https = {**ha, "origin": "https://192.168.1.5:8123"}
        with (
            patch.object(discovery, "mdns_scan", return_value=[*tvs, http, https]) as mdns,
            patch.object(discovery, "ssdp_scan", side_effect=[OSError("private"), []]) as ssdp,
        ):
            result = await self.discover("all")
            self.assertEqual(result["failed"], ["denon", "tv"])
            self.assertEqual(
                result["devices"],
                [
                    {**http, "saved": False},
                    {**https, "saved": True},
                    {**tvs[1], "saved": False},
                    {**tvs[0], "saved": True},
                ],
            )
            # A working search with no reply is different from a broken search.
            self.assertEqual(await self.discover("tv"), {"devices": [], "failed": []})
            ssdp.assert_awaited_with(WIFI, {"tv"})
            mdns.assert_awaited_once_with(WIFI, {"shield", "home_assistant"})
        self.assertEqual(self.profile.file.read_bytes(), before)
        self.assertIsNone(self.room.devices.pairing.pending)

    async def test_mdns_failure_leaves_the_receiver_visible(self):
        receiver = {"device": "denon", "host": "192.168.1.4", "name": "AVR", "model": "AVR"}
        with (
            patch.object(discovery, "mdns_scan", side_effect=discovery.ZeroconfError),
            patch.object(discovery, "ssdp_scan", return_value=[receiver, receiver]) as ssdp,
        ):
            self.assertEqual(
                await self.discover("all"),
                {
                    "devices": [{**receiver, "saved": False}],
                    "failed": ["home_assistant", "shield"],
                },
            )
            self.assertEqual(await self.discover("shield"), {"devices": [], "failed": ["shield"]})
            ssdp.assert_awaited_once_with(WIFI, {"tv", "denon"})

    async def test_end_pairing_discards_late_results(self):
        self.room.lan = SimpleNamespace(pairing_owner="phone", active=True, authorized=lambda _: True)

        async def late_reply(_wifi, _kinds):
            self.room.lan.pairing_owner = None
            return [{"device": "tv", "host": "192.168.1.8", "name": "LG webOS"}]

        with (
            patch.object(discovery, "ssdp_scan", late_reply),
            self.assertRaisesRegex(Problem, "Pairing session ended"),
        ):
            await self.discover("tv", "phone")
