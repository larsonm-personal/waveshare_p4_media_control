import asyncio
import time
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from aiowebostv import WebOsClient
from room_fixture import ORIGIN, SWITCHES, WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.equipment import controls, devices
from desktop.room_pc.equipment.denon import MainZone
from desktop.room_pc.equipment.devices import Equipment
from desktop.room_pc.equipment.monitor import ATTEMPTS, FRESH_SECONDS, RoomWatch, Sample
from desktop.room_pc.errors import Problem, Unauthorized
from desktop.room_pc.network import Wifi
from desktop.room_pc.storage.credentials import seal


class MonitorTests(RoomTest):
    def test_expiry_is_independent_and_filters_snapshot(self):
        room = app.Room(self.profile, enable_simulator=True)
        room.devices.last["denon"] = Sample(
            {"on": True, "input": "BD", "signal": {"codec": "PCM"}},
            checked=10,
            received=time.monotonic() - FRESH_SECONDS,
        )
        room.devices.last["tv"] = Sample({"on": False}, checked=35)
        for local in (True, False):
            state = room.state(local)
            self.assertEqual(state["checked"], {"denon": 10, "tv": 35})
            self.assertEqual(state["readings"]["denon"], {"stale": True})
            self.assertTrue(state["canCopy"])
        self.assertEqual(room.devices.observed(), {"tvOn": False})
        room.devices.last["tv"] = Sample({"error": "Lost connection"})
        self.assertFalse(room.state(True)["canCopy"])

    def test_route_expires_before_diagnostics_and_omits_private_app(self):
        equipment = Equipment(self.profile)
        equipment.last["denon"] = Sample({"on": True, "input": "MPLAY"})
        equipment.last["tv"] = Sample({"on": True, "app_id": "private.app"})
        observed = equipment.observed()
        self.assertEqual(observed["tvSource"], {"input": "", "app": True})
        self.assertNotIn("private.app", str(observed))
        shown = equipment.readings()
        for sample in equipment.last.values():
            sample.received -= 6
        readings = equipment.readings()
        self.assertEqual(readings["expired_inputs"], {"denon": True, "tv": True})
        self.assertEqual(readings["denon"], shown["denon"])
        self.assertEqual(readings["tv"], shown["tv"])
        self.assertNotIn("tvSource", equipment.observed())

    def test_volume_does_not_renew_the_format_or_expire_with_it(self):
        zone = {"on": True, "input": "BD", "sound": "Stereo", "db": -45}
        full = Sample({**zone, "signal": {"codec": "PCM"}}, received=time.monotonic() - FRESH_SECONDS + 5)
        first = MainZone(zone, full)
        second = MainZone({**zone, "db": -46}, first)
        self.assertIn("signal", second.current(second.received))
        self.assertEqual(second.current(second.received + 6), {**zone, "db": -46})
        other = MainZone({**zone, "input": "GAME"}, second)
        self.assertNotIn("signal", other.current(other.received))

    def test_snapshot_uses_processing_settings_without_live_media(self):
        equipment = Equipment(self.profile)
        signal = {
            "codec": "PCM",
            "hdmi_in": "2160p",
            "compression": "Medium",
            "dynamic_volume": "Light",
            "dynamic_eq": False,
            "loudness": None,
        }
        equipment.last["denon"] = Sample(
            {"on": True, "input": "BD", "sound": "Dolby Surround", "signal": signal}
        )
        self.assertEqual(
            equipment.observed(),
            {
                "on": True,
                "input": "BD",
                "sound": "Dolby Surround",
                "audio": {"compression": "Medium", "dynamic_volume": "Light", "dynamic_eq": False},
            },
        )
        equipment.last["denon"] = Sample({"on": False, "signal": signal})
        self.assertEqual(equipment.observed(), {"on": False})

    async def test_watch_uses_one_paired_tv_subscription_and_disconnects(self):
        host = "192.168.1.3"
        self.profile.set("tv", {"host": host, "key": seal("fake-key", "lg/" + host)})
        tv = WebOsClient(host, "fake-key")
        tv.tv_state.channels = []
        await tv.set_power_state({"state": "Active"})
        await tv.set_inputs_state([{"appId": "hdmi", "id": "HDMI1", "label": "Receiver"}])
        await tv.set_current_app_state("hdmi")
        tv.input_connection = SimpleNamespace(send_str=AsyncMock())

        room = app.Room(self.profile)
        with (
            patch("modules.lg_webos.lg_tv.WebOsClient", return_value=tv) as create,
            patch.object(tv, "connect", return_value=True) as connect,
            patch.object(tv, "is_connected", return_value=True) as connected,
            patch.object(tv, "disconnect") as close,
        ):
            room.monitor.start(WIFI)
            try:
                await asyncio.sleep(0)
                shown = room.devices.readings()
                self.assertEqual(shown["tv"]["input_label"], "Receiver")
                self.assertEqual(
                    room.devices.observed(), {"tvOn": True, "tvSource": {"input": "HDMI1", "app": False}}
                )
                action = {"device": "tv", "key": "select"}
                await controls.send(room.devices, lambda: WIFI, action, shown)
                room.monitor.poll()

                # The subscription can enter standby before the room samples it again.
                await tv.set_power_state({"state": "Active Standby"})
                self.assertEqual(room.devices.observed(), {"tvOn": False})
                with self.assertRaises(Problem):
                    await controls.send(room.devices, lambda: WIFI, action, shown)
                tv.input_connection.send_str.assert_awaited_once_with("type:button\nname:ENTER\n\n")

                connected.return_value = False
                self.assertIn("error", room.devices.readings()["tv"])
                self.assertEqual(room.devices.observed(), {})
                connected.return_value = True
                await tv.set_power_state({"state": "Active"})
                room.devices.last["tv"].received -= 6
                self.assertEqual(room.devices.observed(), {"tvOn": True})
                room.devices.last["tv"].received -= FRESH_SECONDS
                self.assertEqual(room.devices.readings()["tv"], {"stale": True})
            finally:
                await room.monitor.stop()
            create.assert_called_once_with(host, "fake-key")
            connect.assert_awaited_once()
            close.assert_awaited_once()
            self.assertFalse(room.devices.locks["tv"].locked())

    async def test_slow_ha_does_not_delay_denon_or_start_duplicate_reads(self):
        self.profile.set("denon", {"host": "192.168.1.10", "model": "AVR-X3900H"})
        self.profile.set(
            "home_assistant",
            {
                "origin": ORIGIN,
                "token": seal("fake", "ha/" + ORIGIN),
                "switches": {"sub_a": {"entity_id": "switch.a"}},
            },
        )
        room = app.Room(self.profile)
        monitor = room.monitor
        self.addAsyncCleanup(monitor.stop)
        started = asyncio.Event()

        async def stall(*_args, **_options):
            started.set()
            await asyncio.Event().wait()

        with (
            patch.object(devices, "read_entities", side_effect=stall) as ha,
            patch.object(devices, "receiver", side_effect=[{"on": True, "input": "BD"}, {"on": False}]),
        ):
            monitor.start(WIFI)
            await asyncio.wait_for(started.wait(), 2)
            await monitor.tasks["denon"]
            self.assertEqual(room.devices.observed(), {"on": True, "input": "BD"})
            monitor.poll()
            await monitor.tasks["denon"]
            self.assertEqual(room.devices.observed(), {"on": False})
            self.assertEqual(ha.await_count, 1)
            pending = monitor.tasks["home_assistant"]
            await monitor.check(Wifi("away", WIFI.ip, 24, 1, "Public"))
            self.assertTrue(pending.cancelled())
            self.assertFalse(monitor.status()["active"])
            self.assertEqual(room.devices.observed(), {})

    async def test_late_poll_cannot_reopen_a_rejected_account(self):
        name = "home_assistant"
        self.profile.set(
            name,
            {
                "origin": ORIGIN,
                "token": seal("fake", "ha/" + ORIGIN),
                "switches": {"sub_a": {"entity_id": "switch.a"}},
                "lighting_scenes": {"movie": {"entity_id": "scene.movie"}},
            },
        )
        self.profile.drive = SimpleNamespace(lighting={"movie": "Movie"})
        equipment = Equipment(self.profile)
        watch = RoomWatch(equipment)
        self.addAsyncCleanup(watch.stop)
        result = asyncio.get_running_loop().create_future()

        async def delayed(*_args, **_options):
            return await result

        with (
            patch.object(devices, "read_entities", side_effect=delayed) as poll,
            patch.object(controls, "activate_scene", side_effect=Unauthorized("denied")),
        ):
            watch.start(WIFI)
            await asyncio.sleep(0)
            poll.assert_awaited_once()
            with self.assertRaises(Unauthorized):
                await controls.lighting(equipment, WIFI, "movie")
            result.set_result(SWITCHES)
            await watch.tasks[name]
            self.assertIn(name, equipment.blocked)
            self.assertEqual(equipment.observed(), {})
            watch.poll()
            await watch.tasks[name]
            poll.assert_awaited_once()

    async def test_watch_retry_limit_recovery_and_auth_stop(self):
        self.profile.set("denon", {"host": "192.168.1.10", "model": "AVR-X3900H"})
        self.profile.set(
            "home_assistant",
            {
                "origin": ORIGIN,
                "token": seal("fake", "ha/" + ORIGIN),
                "switches": {"sub_a": {"entity_id": "switch.a"}},
            },
        )
        room = app.Room(self.profile)
        watch = room.monitor
        self.addAsyncCleanup(watch.stop)
        with (
            patch.object(devices, "receiver", side_effect=Problem("offline")) as receiver,
            patch.object(devices, "read_entities", side_effect=Unauthorized("denied")) as ha,
        ):
            watch.start(WIFI)
            for _ in range(ATTEMPTS + 1):
                await asyncio.gather(*watch.tasks.values())
                watch.poll()
            self.assertEqual(ha.await_count, 1)
            self.assertEqual(receiver.await_count, ATTEMPTS)
            self.assertEqual(room.devices.readings()["denon"]["attempt"], ATTEMPTS)
            watch.next_poll = time.monotonic()
            await watch.check(WIFI)
            self.assertFalse(watch.status()["active"])
            receiver.side_effect = None
            receiver.return_value = {"on": False}
            watch.start(WIFI)
            await asyncio.gather(*watch.tasks.values())
            self.assertEqual(ha.await_count, 1)
            self.assertEqual(room.devices.observed(), {"on": False})
            watch.deadline = time.monotonic()
            await watch.check(WIFI)
            self.assertFalse(watch.status()["active"])
