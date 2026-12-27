"""Real live-room P4 image, local HTTP peers and a simulated LG subscription."""

import asyncio
import time
import unittest
from unittest.mock import Mock, patch

from denon_peer import (
    CABLE,
    DISC,
    DYNAMIC_LIGHT,
    DYNAMIC_OFF,
    HIGH,
    LOW,
    MODE,
    STANDBY,
    VOLUME,
    WAKE,
    DenonPeer,
)
from ha_peer import SUBS, TOKEN, HaPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import addresses, app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import controls, devices, scenes
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.paths import READER
from desktop.room_pc.storage.credentials import seal

RULE = {
    "when": "after_route",
    "if": {"device": "denon", "field": "signal.codec", "equals": "DTS-HD MA"},
    "then": [{"ensure": "receiver.compression", "value": "high"}],
    "else": [{"ensure": "receiver.compression", "value": "low"}],
    "unknown": "fail",
}


@unittest.skipUnless(IMAGE.is_file() and READER.is_file(), "Build the live P4 and puck_receiver first")
class LiveScenes(RoomTest):
    async def asyncSetUp(self):
        self.avr = DenonPeer()
        host = await self.avr.serve(self)
        for adapter in (controls, devices, scenes):
            self.enterContext(patch.object(adapter, "address", return_value=host))
        self.ha = HaPeer()
        self.ha.states.update(dict.fromkeys(SUBS.values(), "on"))
        origin = await self.ha.serve(self)
        self.enterContext(patch.object(addresses, "address", return_value="127.0.0.1"))
        self.profile.set("denon", {"host": "192.168.1.10", "model": self.avr.model})
        self.profile.set("tv", {"host": "192.168.1.11", "model": "webOS", "key": "private"})
        self.profile.set(
            "home_assistant",
            {
                "origin": origin,
                "token": seal(TOKEN, "ha/" + origin),
                "switches": {role: {"entity_id": name} for role, name in SUBS.items()},
            },
        )
        self.room = app.Room(self.profile)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.room.active_wifi = Mock(return_value=WIFI)
        self.room.monitor.wifi = WIFI
        self.dial = self.room.dial
        settings = self.dial.settings
        settings["scene_worker"] = {"timeout_ms": 1800, "max_attempts": 2}
        disc = settings["scenes"][0]
        del disc["audio"]["compression"]
        disc["rules"] = [RULE]
        self.tv = {"on": True}
        self.room.devices.last["tv"] = Sample(self.tv)
        subscription = asyncio.create_task(self.follow_tv())
        self.addCleanup(subscription.cancel)

    async def follow_tv(self):
        # A real paired webOS session publishes even when the state is stable.
        while True:
            self.room.devices.last["tv"] = Sample(self.tv)
            await asyncio.sleep(0.25)

    @property
    def writes(self):
        return [path for path, _ in self.avr.writes]

    async def press(self, **fields):
        await self.dial.frame(self.room.devices.readings())
        await self.press_shown(**fields)

    async def press_shown(self, **fields):
        response = await self.room.input({"version": self.dial.current["version"], **fields}, False)
        self.assertEqual(response.status, 200, response.text)

    async def start(self, x=233, y=233):
        await self.press(page="scenes")
        await self.press(gesture=f"touch {x} {y} {x} {y}")
        self.assertTrue(self.dial.pending_scene, self.dial.current)

    async def finish(self, state):
        await asyncio.wait_for(self.room.scene_task, 28)
        self.assertEqual(self.dial.scene["state"], state, list(self.dial.output))

    async def test_disc_codec_and_no_switch_cycle(self):
        # The late Shield codec would choose Low. Force a second poll before
        # revealing the actual Blu-ray diagnostics.
        observe = scenes.observation
        delayed = []

        def late(devices, starts):
            info = observe(devices, starts)
            current = devices.last["denon"].value
            if current["input"] == "BD" and not delayed:
                delayed.append(True)
                current["signal"]["codec"] = "Dolby TrueHD"
                info["age_ms"]["signal"] = 1800
            return info

        with patch.object(scenes, "observation", late):
            await self.start(130, 130)
            await self.finish("confirmed")
        self.assertTrue(delayed)
        self.assertEqual(self.writes, [DISC, MODE, HIGH, DYNAMIC_OFF])
        self.assertEqual(self.ha.writes(), [])
        self.assertIn("then -> compression High", str(self.dial.output))
        self.assertNotIn("private_", str(self.dial.current))
        # A handheld input override releases the confirmed preset.
        self.avr.source = "MPLAY"
        await self.room.devices.refresh("denon", WIFI)
        frame = await self.dial.frame(self.room.devices.readings())
        self.assertIsNone(frame["scene"])

    async def test_shield_evening_keeps_player_power_separate_from_route(self):
        # Simulate the TV being turned on by hand. A real Shield can stay
        # asleep even after the Denon has woken on the correct input.
        self.avr.power = "STANDBY"
        self.ha.states.update(dict.fromkeys(SUBS.values(), "off"))
        seen = self.room.devices.last
        seen["shield"] = Sample({"on": False})
        await self.press(page="scenes")
        # The local browser fetches the framebuffer as soon as the picker opens.
        await asyncio.gather(self.dial.panel(), self.press_shown(gesture="touch 336 130 336 130"))
        await self.finish("confirmed")
        self.assertEqual(self.writes, [WAKE, MODE, DYNAMIC_OFF])
        self.assertEqual(self.dial.scene["hint"], "Wake Shield")
        self.assertIn("Wake Shield", str(self.dial.current["commands"]))
        self.assertEqual(self.dial.current["navigation"], "No player")
        self.assertTrue(all(self.ha.states[name] == "on" for name in SUBS.values()))

        # A missing power report must clear the wake instruction.
        seen["shield"] = Sample({"error": "offline"})
        unknown = await self.dial.frame(self.room.devices.readings())
        self.assertEqual(unknown["scene"]["hint"], "Check Shield")
        self.assertNotIn("Wake Shield", str(unknown["commands"]))
        seen["shield"] = Sample({"on": True, "app_id": "test.player"})
        awake = await self.dial.frame(self.room.devices.readings())
        self.assertNotIn("hint", awake["scene"])
        self.assertIn("Shield", awake["navigation"])
        self.assertEqual(len(self.ha.writes()), 2)

        self.tv["on"] = False
        await self.start()
        await self.finish("confirmed")
        self.assertEqual(self.writes[-1], STANDBY)
        self.assertEqual(len(self.ha.writes()), 4)
        self.assertTrue(all(self.ha.states[name] == "off" for name in SUBS.values()))
        self.assertNotIn("hint", self.dial.scene)

    async def test_all_off_rechecks_and_wake(self):
        self.tv["on"] = False
        self.dial.settings["scenes"][3].pop("audio")
        self.avr.source = "BT"
        self.ha.delayed.add(SUBS["sub_b"])
        self.ha.lost_reply = True
        await self.start()
        async with asyncio.timeout(15):
            for _ in SUBS:
                await self.ha.received.wait()
                self.ha.received.clear()
        before = time.monotonic()
        self.assertEqual(self.writes, [])
        self.ha.requests.clear()
        await self.finish("confirmed")
        self.assertGreaterEqual(time.monotonic() - before, 3)
        self.assertEqual(self.writes, [STANDBY])
        self.assertIn("Plug B reply missing", str(self.dial.output))
        self.assertEqual(self.ha.writes(), [])  # No duplicate writes after a lost reply.
        self.assertGreaterEqual(self.ha.requests.count("/api/states/" + SUBS["sub_a"]), 2)
        self.assertGreaterEqual(self.ha.requests.count("/api/states/" + SUBS["sub_b"]), 3)
        self.ha.delayed.clear()
        self.ha.lost_reply = False
        await self.start(336, 336)  # Phone leaves the TV in standby.
        await self.finish("confirmed")
        self.assertEqual(self.writes, [STANDBY, WAKE])
        self.assertEqual(len(self.ha.writes()), 2)
        self.assertTrue(all(self.ha.states[name] == "on" for name in SUBS.values()))

    async def test_shield_to_roku_keeps_both_outlets_on(self):
        self.avr.mode, self.avr.dynamic_volume = "Auto", "0"
        self.room.devices.last["shield"] = Sample({"on": True})
        await self.start(336, 130)
        await self.finish("confirmed")
        self.assertEqual(self.writes, [])
        await self.start(130, 336)
        await self.finish("confirmed")
        self.assertEqual(self.dial.scene["id"], "roku")
        self.assertEqual(self.writes, [CABLE, LOW, DYNAMIC_LIGHT])
        self.assertEqual(self.ha.writes(), [])
        for outlet in SUBS.values():
            self.assertEqual(self.ha.states[outlet], "on")
            self.assertGreaterEqual(self.ha.requests.count("/api/states/" + outlet), 2)

    async def test_off_confirmation_tracks_protected_outlets(self):
        self.tv["on"] = False
        self.avr.power = "STANDBY"
        self.ha.states.update(dict.fromkeys(SUBS.values(), "off"))
        await self.start()
        await self.finish("confirmed")

        # A change made elsewhere must not leave All off confirmed or send a command.
        self.ha.states[SUBS["sub_a"]] = "on"
        await self.room.devices.refresh("home_assistant", WIFI)
        frame = await self.dial.frame(self.room.devices.readings())
        self.assertEqual(frame["scene"]["state"], "blocked")
        self.assertIn("Plug A", frame["scene"]["reason"])
        self.assertIn("Retry off", str(frame["commands"]))
        self.assertEqual(self.ha.writes(), [])
        await self.press(gesture="touch 233 233 233 233")
        await self.finish("confirmed")
        self.assertEqual(self.ha.writes(), [("/api/services/switch/turn_off", {"entity_id": SUBS["sub_a"]})])

        self.ha.unreachable.add(SUBS["sub_b"])
        await self.room.devices.refresh("home_assistant", WIFI)
        frame = await self.dial.frame(self.room.devices.readings())
        self.assertEqual(frame["scene"]["state"], "blocked")
        self.assertIn("Plug B", frame["scene"]["reason"])
        self.assertEqual(len(self.ha.writes()), 1)
        self.assertEqual(self.writes, [])

    async def test_only_second_outlet_lost_at_final_check(self):
        self.tv["on"] = False
        self.avr.muted = False
        self.dial.settings["volume_ceiling_db"] = -40.0
        self.ha.states.update(dict.fromkeys(SUBS.values(), "off"))
        publish = self.dial.publish

        def lose_second_plug(result, readings):
            publish(result, readings)
            if any("Protected switches off" in line for line in result.get("output", [])):
                self.ha.unreachable.add(SUBS["sub_b"])

        # Fail only B after the firmware has seen both Off and started the lead.
        with patch.object(self.dial, "publish", lose_second_plug):
            await self.start()
            await self.finish("blocked")
        self.assertEqual(self.writes, [])
        self.assertEqual(self.dial.scene["reason"], "Plug B timed out")
        outlets = self.room.devices.readings()["home_assistant"]
        self.assertEqual(outlets["sub_a"]["state"], "off")
        self.assertEqual(outlets["sub_b"]["state"], "unknown")
        self.assertNotIn("private_", str(self.dial.current))

        # A blocked shutdown must not disable direct manual volume.
        await self.press(page="home")
        await self.press(gesture="turn -1")
        self.assertEqual(self.writes, [VOLUME + "-43.0"])
        self.assertIn("Denon confirmed -43.0 dB", str(self.dial.output))
        self.avr.writes.clear()
        await self.press(page="scenes")
        self.ha.unreachable.clear()
        self.ha.requests.clear()
        await self.press(gesture="touch 233 233 233 233")  # Retry off
        await self.finish("confirmed")
        self.assertEqual(self.writes, [STANDBY])
        self.assertEqual(self.ha.writes(), [])
        for outlet in SUBS.values():
            self.assertGreaterEqual(self.ha.requests.count("/api/states/" + outlet), 2)

    async def test_stuck_plug_retry_and_cancel(self):
        self.ha.stuck = True
        self.ha.states[SUBS["sub_a"]] = "off"
        self.tv["on"] = False
        await self.start()
        await self.finish("blocked")
        self.assertIn("Plug B", self.dial.scene["reason"])
        self.assertEqual(len(self.ha.writes()), 2)
        self.assertIn("retry 1/1", str(self.dial.output))
        self.assertEqual(self.writes, [])
        self.assertIn("Retry off", str(self.dial.current["commands"]))
        # Cancel during a slow read. Its delayed result must not send a write.
        started = asyncio.Event()
        release = asyncio.Event()

        async def slow_read(_devices, _wifi):
            started.set()
            await release.wait()
            return {}

        with patch.object(scenes, "sample", slow_read):
            await self.press(gesture="touch 233 233 233 233")
            await asyncio.wait_for(started.wait(), 4)
            self.assertIn("Cancel", str(self.dial.current["commands"]))
            await self.press(gesture="touch 233 233 233 233")
            release.set()
            await asyncio.gather(self.room.scene_task, return_exceptions=True)
        self.assertIsNone(self.dial.pending_scene)
        self.assertIn("Cancelled Off", str(self.dial.output))
        self.assertEqual(len(self.ha.writes()), 2)
        self.assertEqual(self.writes, [])

    async def slow_shutdown(self):
        self.tv["on"] = False
        self.ha.release.clear()
        self.addCleanup(self.ha.release.set)
        await self.start()
        first = self.dial.current["version"]
        await asyncio.wait_for(self.ha.received.wait(), 8)
        self.assertIn("Cancel", str(self.dial.current["commands"]))
        self.assertNotEqual(first, self.dial.current["version"])
        return first

    async def test_cancel_with_first_switch_request_in_flight(self):
        first = await self.slow_shutdown()
        # The browser still shows Cancel from the first frame. A progress
        # update must not disable that tap or authorize a stale volume turn.
        stale = await self.room.input({"version": first, "gesture": "turn 1"}, False)
        self.assertEqual(stale.status, 409)
        cancel = {"version": first, "gesture": "touch 233 233 233 233"}
        response = await self.room.input(cancel, False)
        self.assertEqual(response.status, 200, response.text)
        self.assertIsNone(self.dial.pending_scene)
        # Once Cancel becomes All off, that same touch cannot shut the room down.
        self.assertEqual((await self.room.input(cancel, False)).status, 409)
        self.assertIn("Cancelled Off", str(self.dial.output))
        self.assertIn("Plug A off may still take effect", str(self.dial.output))
        self.ha.release.set()
        await self.room.scene_write
        self.assertEqual(self.ha.states[SUBS["sub_a"]], "off")
        self.assertEqual(self.ha.states[SUBS["sub_b"]], "on")
        self.assertEqual(len(self.ha.writes()), 1)
        self.assertEqual(self.writes, [])

    async def test_replace_shutdown_while_first_switch_is_changing(self):
        self.avr.source = "BT"
        self.dial.settings["scenes"][3].pop("audio")
        await self.slow_shutdown()
        await self.press_shown(gesture="touch 336 336 336 336")  # Phone
        self.assertEqual(self.dial.scene["id"], "phone")
        self.ha.release.set()
        await self.finish("confirmed")
        # The old Off could still take effect. Only that outlet needs turning back on.
        self.assertEqual(
            self.ha.writes(),
            [
                ("/api/services/switch/turn_off", {"entity_id": SUBS["sub_a"]}),
                ("/api/services/switch/turn_on", {"entity_id": SUBS["sub_a"]}),
            ],
        )
        self.assertEqual(self.writes, [])

    async def test_cancel_during_firmware_poll_prevents_unsent_write(self):
        self.tv["on"] = False
        ready, resume = asyncio.Event(), asyncio.Event()
        exchange = self.dial.board.request

        async def pause(report):
            result = await exchange(report)
            if "scene_action" in result:
                ready.set()
                await resume.wait()
            return result

        # The P4 has picked an action, but Webmin has not dispatched it yet.
        with patch.object(self.dial.board, "request", pause):
            await self.start()
            await asyncio.wait_for(ready.wait(), 8)
            cancel = {"version": self.dial.current["version"], "gesture": "touch 233 233 233 233"}
            pending = asyncio.create_task(self.room.input(cancel, False))
            await asyncio.sleep(0)
            resume.set()
            response = await pending
            self.assertEqual(response.status, 200, response.text)
            if self.room.scene_write:
                await self.room.scene_write
        self.assertIsNone(self.dial.pending_scene)
        self.assertEqual(self.ha.writes(), [])
        self.assertEqual(self.writes, [])

    async def test_lan_loss_during_write_does_not_resume_after_reconnect(self):
        await self.slow_shutdown()
        self.room.active_wifi.return_value = None
        self.ha.release.set()
        await self.finish("blocked")
        self.assertEqual(self.dial.scene["reason"], "Room disconnected")
        self.room.active_wifi.return_value = WIFI
        await self.room.devices.refresh("home_assistant", WIFI)
        await self.press(page="home")
        await self.press(page="scenes")
        self.assertIsNone(self.dial.pending_scene)
        self.assertIn("Retry off", str(self.dial.current["commands"]))
        self.assertEqual(len(self.ha.writes()), 1)
        self.assertEqual(self.writes, [])

    async def test_missing_adapter_and_stale_feedback(self):
        await self.start()
        await self.finish("blocked")
        self.assertIn("TV power", self.dial.scene["reason"])
        self.assertEqual(self.ha.writes(), [])
        self.tv["on"] = False
        observe = scenes.observation

        def stale(devices, starts):
            info = observe(devices, starts)
            info["age_ms"]["home_assistant"] = 6000
            return info

        with patch.object(scenes, "observation", stale):
            await self.start()
            await self.finish("blocked")
        self.assertIn("Plug A", self.dial.scene["reason"])
        self.assertEqual(self.ha.writes(), [])
        self.assertEqual(self.writes, [])

        # Detect the missing second link before switching the first plug.
        del self.profile.data["home_assistant"]["switches"]["sub_b"]
        await self.start()
        await self.finish("blocked")
        self.assertIn("Plug B not linked", self.dial.scene["reason"])
        self.assertEqual(self.ha.writes(), [])
        self.assertEqual(self.writes, [])
