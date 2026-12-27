"""Exercise the long-lived listener without using the saved room or its devices."""

import asyncio
import sys
import time
from unittest.mock import AsyncMock, patch

import aiohttp
from aiohttp import web
from room_fixture import WIFI, RoomTest

from desktop.room_pc import live_host, network, portal, server, source_watch


class ReloadTests(RoomTest):
    def test_source_changes(self):
        root = self.path
        script = "desktop/room_pc/web/room.js"
        for path in (
            script,
            "pc_usb/room.jsonc",
            "desktop/room_pc/.venv/a.py",
            "hardware/build-live/log.js",
            "modules/x/tests/test.py",
            "hardware/main/key.local.h",
        ):
            file = root / path
            file.parent.mkdir(exist_ok=True, parents=True)
            file.write_text("a", encoding="ascii")
        before = source_watch.sources(root)
        self.assertEqual(set(before), {script})
        changes = source_watch.Changes(before)
        (root / script).write_text("save", encoding="ascii")
        after = source_watch.sources(root)
        self.assertFalse(changes.ready(after))
        self.assertEqual(source_watch.targets(changes.ready(after)), {"web"})
        changes.failed = after
        self.assertFalse(changes.ready(after))
        (root / script).unlink()
        self.assertFalse(changes.ready({}))
        self.assertEqual(changes.ready({}), {script})
        changes.accept({})
        self.assertFalse(changes.ready({}))
        self.assertEqual(source_watch.targets({"src/ui/page.cpp"}), {"native", "p4"})
        self.assertEqual(source_watch.targets({source_watch.IMAGE}), {"restart"})

    async def test_listener_survives_restart(self):
        host = live_host.LiveHost(self.profile)
        await host.setup()
        self.addAsyncCleanup(host.close)
        await web.TCPSite(host.listener, "127.0.0.1", 0).start()
        url = "http://127.0.0.1:" + str(host.listener.addresses[0][1])
        old = host.room
        old.load_settings()
        headers = {"Host": portal.LOCAL, "Origin": portal.LOCAL_URL, "X-Puck": "1"}
        async with aiohttp.ClientSession(
            url, headers=headers, cookies={portal.COOKIE: old.portal.local_session}
        ) as client:
            async with client.get("/") as response:
                self.assertIn('data-build="' + old.portal.build + '"', await response.text())
            revision = old.portal.build
            old.portal.refresh_assets()
            async with client.post("/api/quit", json={}, headers={"X-Puck-Build": revision}) as response:
                self.assertEqual(response.status, 409)
                self.assertTrue((await response.json())["reload"])
            self.assertFalse(old.stop.is_set())
            host.monitor = asyncio.create_task(old.watch())
            try:
                with patch.dict(sys.modules):
                    await host.restart(True)
                self.assertIsNot(old, host.room)
                self.assertTrue(host.room.dial.board.running)
                self.assertEqual(host.room.portal.ticket, old.portal.ticket)
                async with client.get("/api/state") as response:
                    self.assertEqual(response.status, 200)
                    self.assertIn("dial", await response.json())
            finally:
                host.room.stop.set()
                await host.monitor

    async def test_explicit_upgrade_keeps_old_room_until_approved(self):
        current = live_host.LiveHost(self.profile)
        replacement = live_host.LiveHost(self.profile)
        for host in (current, replacement):
            await host.setup()
            self.addAsyncCleanup(host.close)
        await web.TCPSite(current.listener, "127.0.0.1", 0).start()
        address = "127.0.0.1:" + str(current.listener.addresses[0][1])
        url = "http://" + address
        lan = current.room.lan
        lan.site, lan.wifi = AsyncMock(), WIFI
        lan.checked_at = time.monotonic()
        ticket = current.room.portal.ticket

        async def approve(*_args, before_bind):
            self.assertFalse(current.room.stop.is_set())
            await before_bind()
            self.assertTrue(current.room.stop.is_set())

        with (
            patch.object(portal, "LOCAL", address),
            patch.object(portal, "LOCAL_URL", url),
            patch.object(server, "LOCAL_URL", url),
            patch.object(server, "bind_local", new_callable=AsyncMock) as bind,
            patch.object(replacement.room, "wifi", return_value=WIFI),
            patch.object(replacement.room.lan, "start", side_effect=PermissionError) as start,
        ):
            with self.assertRaises(PermissionError):
                await server.existing(replacement, ticket, url, True)
            self.assertFalse(current.room.stop.is_set())
            bind.assert_not_awaited()
            start.side_effect = approve
            self.assertTrue(await server.existing(replacement, ticket, url, True))
            bind.assert_awaited_once_with(replacement)

    async def test_build_failure_then_web_edit(self):
        host = live_host.LiveHost(self.profile)
        await host.setup()
        self.addAsyncCleanup(host.close)
        old = host.room
        build_id = old.portal.build
        snapshot = {"src/main.cpp": 1, "desktop/room_pc/web/room.js": 1}

        async def wait_until(condition):
            async with asyncio.timeout(5):
                while not condition():
                    if running.done():
                        await running
                        self.fail("Watcher stopped")
                    await asyncio.wait([running], timeout=0.01)

        with (
            patch.object(source_watch, "LOG", self.path / "test.log"),
            patch.object(source_watch, "sources", side_effect=snapshot.copy) as walk,
            patch.object(source_watch, "build", side_effect=RuntimeError("test")) as build,
        ):
            running = asyncio.create_task(host.run(interval=0.02))
            try:
                await wait_until(lambda: walk.call_count >= 2)
                snapshot["src/main.cpp"] = 2
                await wait_until(lambda: "failed" in old.code_update)
                self.assertEqual(old.portal.build, build_id)
                self.assertFalse(old.stop.is_set())
                snapshot.update({"src/main.cpp": 1, "desktop/room_pc/web/room.js": 2})
                await wait_until(lambda: old.portal.build != build_id)
                self.assertIs(host.room, old)
                self.assertFalse(old.code_update)
                build.assert_called_once_with({"native", "p4"})
            finally:
                host.room.stop.set()
                await running

    async def test_lan_keeps_session_and_backoff_but_drops_pairing(self):
        old = network.Lan(self.profile)
        new = network.Lan(self.profile)
        old.site, old.wifi = AsyncMock(), WIFI
        old.checked_at = time.monotonic()
        old.sessions["phone"] = old.checked_at + 60
        old.next_try, old.delay = old.checked_at + 4, 8
        old.verifier = "saved"
        old.pairing_owner = "phone"
        new.inherit_listener(old)
        self.assertTrue(new.active and new.authorized("phone"))
        self.assertIsNone(new.pairing_owner)
        self.assertEqual((new.next_try, new.delay), (old.next_try, old.delay))
        self.assertIsNone(old.site)
        site = new.site
        await new.check(None)
        site.stop.assert_awaited_once()
