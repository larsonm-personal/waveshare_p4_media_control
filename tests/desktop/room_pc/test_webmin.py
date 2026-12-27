import asyncio
import json
import re
import shutil
import ssl
import subprocess
import time
import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

import aiohttp
from aiohttp import web
from room_fixture import SWITCHES, WIFI, RoomTest

from desktop.firmware import webmin
from desktop.room_pc import app, network, portal
from desktop.room_pc.equipment import devices, discovery
from desktop.room_pc.network import OPENSSL, Wifi, tls


class WebminTests(RoomTest):
    async def test_running_host_keeps_matching_pairing_assets(self):
        script = self.path / "setup.js"
        script.write_text("first()", encoding="ascii")
        with patch.dict(portal.FILES, {"/setup.js": script}):
            room = app.Room(self.profile, load=False)
            self.addAsyncCleanup(room.runner.cleanup)
            await room.runner.setup()
            script.write_text("second()", encoding="ascii")
            response = await room.portal.static(SimpleNamespace(path="/setup.js"))
            self.assertEqual(response.body, b"first()")
            self.assertEqual(response.content_type, "text/javascript")

    @unittest.skipUnless(shutil.which("node"), "Webmin panel tests require Node")
    def test_panel_monitor(self):
        subprocess.run(["node", portal.ROOT / "tests/desktop/room_pc/check_panel.mjs"], check=True)

    @unittest.skipUnless(shutil.which("node"), "Webmin gesture tests require Node")
    def test_remote_gestures(self):
        for script in (
            "modules/local_admin/tests/check_knob.mjs",
            "tests/desktop/remotes/check_viewport.mjs",
        ):
            subprocess.run(["node", portal.ROOT / script], check=True)

    @unittest.skipUnless(shutil.which("node"), "Webmin remote edits require Node")
    def test_undo_remote_button(self):
        subprocess.run(["node", portal.ROOT / "tests/desktop/remotes/check_button_edits.mjs"], check=True)

    @unittest.skipUnless(shutil.which("node"), "Webmin route comparisons require Node")
    def test_route_comparison(self):
        subprocess.run(["node", portal.ROOT / "tests/desktop/room_pc/check_routes.mjs"], check=True)

    def test_page_assets_are_served(self):
        page = portal.FILES["/"].read_text(encoding="ascii")
        for path in re.findall(r'(?:src|href)="(/[^"]+)"', page):
            with self.subTest(path=path):
                self.assertIn(path, portal.FILES)
                self.assertTrue(portal.FILES[path].is_file())

    async def test_sharing_keeps_idle_server_up_until_wifi_check_fails(self):
        room = app.Room(self.profile)
        room.portal.last_seen = time.monotonic() - 86400
        site = AsyncMock()
        room.lan.site, room.lan.wifi = site, WIFI
        room.lan.sessions["browser"] = time.monotonic() + 600

        # Run one pass each with no browser open, then a failed Wi-Fi check.
        for current in (WIFI, None):
            room.stop.clear()

            async def read(wifi=current):
                room.stop.set()
                return wifi

            with patch.object(app.WifiProbe, "read", side_effect=read) as probe:
                await room.watch()
                probe.assert_awaited_once()
            self.assertEqual(room.lan.active, current is not None)
        site.stop.assert_awaited_once()
        self.assertFalse(room.lan.sessions)

    @unittest.skipUnless(OPENSSL.exists(), "Git for Windows OpenSSL required")
    async def test_lan_login_and_lifetime(self):
        room = app.Room(self.profile)
        context, fingerprint = await asyncio.to_thread(tls, self.path, "127.0.0.1")
        self.assertEqual(len(fingerprint.split(":")), 32)
        trust = ssl.create_default_context(cafile=str(self.path / "webmin.crt"))
        lan = room.lan
        await room.runner.setup()
        self.addAsyncCleanup(room.runner.cleanup)
        lan.site = web.TCPSite(room.runner, "127.0.0.1", 0, ssl_context=context)
        await lan.site.start()
        lan.wifi = Wifi("example", "127.0.0.1", 24, 1, "Private")
        await lan.check(lan.wifi)
        lan.verifier = await asyncio.to_thread(webmin.encode, b"example only", "0" * 32)
        port = room.runner.addresses[0][1]
        url = f"https://127.0.0.1:{port}"
        headers = {"Origin": url, "X-Puck": "1"}
        async with aiohttp.ClientSession(
            url,
            headers=headers,
            connector=aiohttp.TCPConnector(ssl=trust),
            cookie_jar=aiohttp.CookieJar(unsafe=True),
        ) as client:
            with patch.object(portal, "PORT", port):
                self.assertEqual((await client.get("/api/ready")).status, 404)
                self.assertEqual((await client.get("/sim")).status, 401)
                self.assertEqual((await client.get("/api/buttons")).status, 401)
                self.assertEqual((await client.get("/api/scene-history")).status, 401)
                self.assertEqual((await client.post("/api/buttons", json={})).status, 401)
                self.assertEqual((await client.post("/api/remote-view", json={})).status, 401)
                self.assertEqual((await client.post("/api/remote-position", json={})).status, 401)
                attempt = {"password": "example only"}
                self.assertEqual((await client.post("/api/login", json={"password": "wrong"})).status, 400)
                self.assertEqual((await client.post("/api/login", json=attempt)).status, 400)
                self.assertEqual(lan.delay, 2)
                lan.next_try = 0
                login = await client.post("/api/login", json=attempt)
                self.assertEqual(login.status, 200)
                self.assertTrue(login.cookies[portal.COOKIE]["secure"])
                status = await (await client.get("/api/state")).json()
                self.assertNotIn("profile", status)
                self.assertEqual((await client.get("/api/scene-history")).status, 409)
                if "dial" in status:
                    room.dial.history.observe(None, {"scene": {"state": "pending", "run": 1, "slot": 2}})
                    report = await (await client.get("/api/scene-history")).json()
                    self.assertEqual(report["events"][0]["slot"], 2)
                    editor = await (await client.get("/api/buttons")).json()
                    self.assertFalse(editor["devices"]["denon"]["configured"])
                    self.assertNotIn("profile", editor)
                    preview = {
                        "action": "preview",
                        "revision": editor["revision"],
                        "draft": json.dumps(editor["pages"]),
                    }
                    response = await client.post("/api/buttons", json=preview)
                    self.assertEqual((await response.json())["Home"][0], status["dial"]["commands"])
                    self.assertEqual(
                        (
                            await client.post(
                                "/api/buttons", json=preview, headers={"Origin": "https://other.test"}
                            )
                        ).status,
                        403,
                    )
                self.assertEqual((await client.get("/sim")).status, 404)
                self.assertEqual((await client.get("/api/boot")).status, 404)
                for route in (
                    "watch",
                    "refresh",
                    "share",
                    "tv",
                    "shield-start",
                    "allow-pairing",
                    "cancel-pairing",
                    "folder",
                    "reload",
                    "volume-limit",
                    "password",
                    "discover",
                    "switches",
                    "check-links",
                    "assign",
                    "quit",
                ):
                    self.assertEqual((await client.post("/api/" + route, json={})).status, 403)

                self.assertNotIn("roles", status)
                self.assertEqual((await client.get("/api/panel")).status, 404)
                unlock = {"allow": True, "password": "example only"}
                lan.next_try = 0
                bad = await client.post("/api/allow-pairing", json={"allow": True, "password": "wrong"})
                self.assertEqual(bad.status, 400)
                self.assertFalse(lan.pairing_owner)
                self.assertEqual((await client.post("/api/allow-pairing", json=unlock)).status, 400)
                lan.next_try = 0
                allowed = await client.post("/api/allow-pairing", json=unlock)
                self.assertTrue((await allowed.json())["pairing"])
                self.assertEqual(lan.pairing_owner, login.cookies[portal.COOKIE].value)
                self.assertFalse(json.loads((await room.live_state(False, owner="other")).body)["pairing"])
                rows = [{"device": "shield", "host": "192.168.1.4", "name": "Shield"}]
                with (
                    patch.object(app, "wifi_now", return_value=WIFI),
                    patch.object(discovery, "scan", return_value=(rows, [])) as scan,
                ):
                    found = await client.post("/api/discover", json={"device": "shield"})
                    self.assertEqual(
                        await found.json(), {"devices": [{**rows[0], "saved": False}], "failed": []}
                    )
                    scan.assert_awaited_once_with(WIFI, "shield")
                    self.assertEqual(
                        (await (await client.get("/api/state")).json())["roles"], self.profile.roles
                    )
                    with patch.object(devices, "read_entities", return_value=SWITCHES):
                        form = {"origin": "https://192.168.1.5:8123", "token": "fixture", "attempt": "phone"}
                        found = await client.post("/api/switches", json=form)
                        self.assertEqual(
                            await found.json(), {"choices": SWITCHES, "accessories": [], "assigned": {}}
                        )
                        review = {
                            "origin": form["origin"],
                            "attempt": "phone",
                            "switches": {"sub_a": "switch.a", "sub_b": "switch.b"},
                        }
                        checked = await client.post("/api/check-links", json=review)
                        self.assertEqual(await checked.json(), {"states": {"sub_a": "off", "sub_b": "on"}})
                        self.assertNotIn("home_assistant", self.profile.data)
                    cancel = {"device": "home_assistant", "attempt": "phone"}
                    self.assertEqual((await client.post("/api/cancel-pairing", json=cancel)).status, 200)
                    self.assertIsNone(room.devices.candidate)
                    self.assertTrue(lan.pairing_owner)
                    self.assertEqual((await client.post("/api/folder", json={})).status, 403)

                # Advance just the LAN clock. A stale network check blocks access
                # until verified again. Regular requests keep a login alive.
                now = time.monotonic()
                clock = SimpleNamespace(monotonic=lambda: now)
                with patch.object(network, "time", clock):
                    for _ in range(3):
                        now += 600
                        self.assertEqual((await client.get("/api/state")).status, 403)
                        await lan.check(lan.wifi)
                        self.assertEqual((await client.get("/api/state")).status, 200)

                    now += 86400
                    await lan.check(lan.wifi)
                    self.assertEqual(lan.status()["subnet"], "127.0.0.0/24")
                    self.assertNotIn("seconds", lan.status())
                    self.assertFalse(lan.sessions)
                    self.assertEqual((await client.get("/api/state")).status, 401)
                    self.assertEqual((await client.post("/api/login", json=attempt)).status, 200)
                    await lan.check(Wifi("other", "127.0.0.1", 24, 1, "Private"))
                    self.assertIsNone(lan.site)
                    self.assertFalse(lan.pairing_owner)
                    self.assertFalse(lan.sessions)
                    self.assertFalse(room.runner.addresses)
