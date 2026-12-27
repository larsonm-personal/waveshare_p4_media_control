"""Real live-room P4 image, local HTTP peers and a simulated LG subscription."""

import asyncio
import json
import time
import unittest
from unittest.mock import patch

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
from room_fixture import WIFI, RoomTest, reconnect_wifi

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
        self.room.active_wifi = lambda: self.room.monitor.wifi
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
            if self.room.monitor.wifi:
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

    def shield_route(self):
        shield = self.dial.settings["scenes"][1]
        shield["ensure"] = {"tv.input": "HDMI2"}
        del shield["audio"]  # Only the route is at issue in these tests.
        self.room.devices.last["shield"] = Sample({"on": True, "app_id": "test.player"})

    def foreground(self, port=None, *, app=None):
        # The two HDMI ports have identical user labels.
        self.tv = {"on": True, "input_id": port, "input_label": "Receiver", "app_id": app}
        self.room.devices.last["tv"] = Sample(self.tv)

    async def start_waiting_for_tv(self):
        waiting = asyncio.Event()
        publish = self.dial.publish

        def observe(reply, readings):
            publish(reply, readings)
            if self.dial.scene and self.dial.scene.get("step") == "TV input":
                waiting.set()

        with patch.object(self.dial, "publish", observe):
            await self.start(336, 130)
            await asyncio.wait_for(waiting.wait(), 12)
        self.assertTrue(self.dial.pending_scene, self.dial.scene)
        self.assertEqual(self.dial.current["navigation"], "No player")

    async def test_delayed_tv_input_and_manual_app_change(self):
        self.shield_route()
        self.foreground("HDMI1", app="hdmi.one")
        await self.start_waiting_for_tv()
        self.assertIn("TV input differs", self.dial.scene["hint"])
        self.foreground("HDMI2", app="hdmi.two")
        await self.finish("confirmed")
        self.assertIn("Shield", self.dial.current["navigation"])
        self.assertEqual(self.writes, [])
        self.assertEqual(self.ha.writes(), [])

        # Denon is still on MPLAY. A built-in app must invalidate both
        # confirmation and automatic routing, even without another selection.
        self.foreground(app="private_app")
        await self.press(page="home")
        self.assertIsNone(self.dial.scene)
        self.assertIn("TV app active", str(self.dial.current["commands"]))
        self.assertNotIn("private_app", str(self.dial.current))
        released = self.dial.history.events[-1]
        self.assertEqual(
            (released["event"], released["subject"], released["observed"]), ("withdrawn", "tv_input", "app")
        )
        self.assertNotIn("private_app", str(self.dial.history.report()))
        self.assertEqual(self.dial.current["navigation"], "No player")
        with patch.object(self.room, "dispatch", side_effect=AssertionError("Unexpected key")):
            await self.press(usage=0x50)
            await self.press(gesture="touch 233 233 233 233")
        # Age each end of the route independently of emulator speed.
        denon = self.room.devices.last["denon"]
        denon.received = time.monotonic()
        self.foreground("HDMI2", app="hdmi.two")
        frame = await self.dial.frame(self.room.devices.readings())
        self.assertIn("Shield", frame["navigation"])
        self.room.devices.last["tv"].received -= 6
        stale = await self.dial.frame(self.room.devices.readings())
        self.assertEqual(stale["navigation"], "No player")
        self.assertIn("TV input unknown", str(stale["commands"]))
        self.foreground("HDMI2", app="hdmi.two")
        denon.received -= 6
        stale = await self.dial.frame(self.room.devices.readings())
        self.assertEqual(stale["navigation"], "No player")
        self.assertIn("Input expired", str(stale["commands"]))

    async def test_unknown_tv_input_exhausts_reads_without_after_route_writes(self):
        self.shield_route()
        self.foreground()
        self.ha.states.update(dict.fromkeys(SUBS.values(), "off"))
        self.dial.settings["scene_worker"] = {"timeout_ms": 1250, "max_attempts": 2}
        await self.start(336, 130)
        await self.finish("blocked")
        self.assertIn("TV input unknown", self.dial.scene["reason"])
        self.assertIn("Read retry 1/1", str(self.dial.output))
        last = self.dial.history.events[-2]
        self.assertEqual(
            (last["subject"], last["tv_input"], last["phase"]), ("tv_input", "unknown", "failed")
        )
        self.assertEqual(self.dial.current["navigation"], "No player")
        self.assertEqual(self.writes, [])
        self.assertEqual(self.ha.writes(), [])

    async def test_player_waits_for_the_last_scene_step(self):
        self.shield_route()
        self.foreground("HDMI2", app="hdmi.two")
        self.ha.states[SUBS["sub_b"]] = "off"
        self.ha.release.clear()
        try:
            await self.start(336, 130)
            await asyncio.wait_for(self.ha.received.wait(), 12)
            # Both inputs match, but the final outlet has not acknowledged.
            waiting = self.dial.current
            self.assertTrue(self.dial.pending_scene)
            self.assertEqual(waiting["navigation"], "No player")
            with patch.object(self.room, "dispatch", side_effect=AssertionError("Unexpected key")):
                await self.press(usage=79)
                await self.press(gesture="touch 233 233 233 233")
        finally:
            self.ha.release.set()
        await self.finish("confirmed")
        self.assertIn("Shield", self.dial.current["navigation"])
        # A late Webmin request belongs to the pending frame.
        stale = await self.room.input({"version": waiting["version"], "usage": 79}, False)
        self.assertEqual(stale.status, 409)
        self.assertEqual(len(self.ha.writes()), 1)
        self.assertEqual(self.writes, [])

    async def test_cancel_tv_input_wait(self):
        self.shield_route()
        self.foreground(app="private_app")
        self.ha.states.update(dict.fromkeys(SUBS.values(), "off"))
        await self.start_waiting_for_tv()
        self.assertIn("TV app active", self.dial.scene["hint"])
        await self.press(page="scenes")
        await self.press(gesture="touch 233 233 233 233")
        self.foreground("HDMI2")
        frame = await self.dial.frame(self.room.devices.readings())
        self.assertIsNone(frame["scene"])
        self.assertIn("Cancelled Shield", str(self.dial.output))
        self.assertEqual(self.writes, [])
        self.assertEqual(self.ha.writes(), [])

    async def test_full_remote_returns_to_the_running_scene_without_reselecting_it(self):
        await self.start(130, 130)
        await self.finish("confirmed")
        run = self.dial.scene["run"]
        writes = self.writes
        await self.press(gesture="touch 307 75 307 75")
        self.assertEqual(self.dial.page, "handsets")
        # No disc profile in this room. Other quadrants stay where they were.
        await self.press(gesture="touch 130 336 130 336")
        self.assertEqual(self.dial.page, "handsets")
        await self.press(gesture="touch 336 336 336 336")
        self.assertEqual(self.dial.panel_role, "shield")
        await self.press(gesture="turn 2")
        await self.press(gesture="touch 137 77 137 77")
        self.assertEqual(self.dial.page, "home")
        self.assertEqual(self.dial.scene["run"], run)
        self.assertEqual(self.writes, writes)
        self.assertEqual(self.ha.writes(), [])

    async def test_only_a_confirmed_preset_controls_home_on_a_shared_input(self):
        settings = self.dial.settings
        settings["scenes"][3] = {**settings["scenes"][1], "id": "late", "label": "Late"}
        settings["pages"]["home"]["by_scene"] = {
            "shield": {"top": {"action": "handset.press", "role": "shield", "button": "home"}},
            "late": {"top": {"action": "handset.press", "role": "tv", "button": "heart"}},
        }
        self.room.devices.last["denon"] = Sample({"on": True, "db": -45, "muted": False, "input": "MPLAY"})
        await self.press(page="home")
        self.assertNotIn("heart", str(self.dial.current["commands"]))
        self.assertNotIn("home", str(self.dial.current["commands"]))
        self.assertFalse(self.dial.scene)
        for y, label in ((336, "heart"), (130, "home")):
            await self.start(336, y)
            await self.finish("confirmed")
            await self.press(page="home")
            self.assertIn(label, str(self.dial.current["commands"]))

    async def test_disc_codec_and_no_switch_cycle(self):
        # The late Shield codec would choose Low. Force a second poll before
        # revealing the actual Blu-ray diagnostics.
        # Use the normal read budget for the second diagnostics poll.
        self.dial.settings["scene_worker"]["timeout_ms"] = 4000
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
        # An open emulator monitor can read the framebuffer during a picker tap.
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

        # Downloading uses recorded firmware checks, never a new equipment poll.
        self.assertTrue(self.dial.current["hasSceneHistory"])
        self.assertNotIn("scene_sample", self.dial.current)
        with patch.object(self.dial.board, "request", side_effect=AssertionError("Unexpected refresh")):
            response = await self.room.read("scene-history", False, None)
        self.assertEqual(response.status, 200)
        for private in (*SUBS, *SUBS.values(), TOKEN, "192.168.", "test.player", "MPLAY", "Plug A", "Shield"):
            self.assertNotIn(private, response.text)
        report = json.loads(response.text)
        self.assertEqual(report["dropped"], 0)
        events = report["events"]
        times = [event["elapsed_ms"] for event in events]
        self.assertEqual(times[0], 0)
        self.assertEqual(times, sorted(times))
        self.assertEqual([e["slot"] for e in events if e["event"] == "selected"], [2, 0])
        ready = [e for e in events if e.get("phase") == "ready"]
        self.assertEqual(
            [(e["denon"], e["switches"]) for e in ready], [("on", ["on", "on"]), ("off", ["off", "off"])]
        )
        self.assertEqual((ready[0]["denon_input"], ready[0]["shield"]), ("match", "off"))
        off = [e for e in events if e["run"] == 2]
        requests = [e for e in off if e.get("phase") == "request"]
        self.assertEqual([e.get("switch", e["subject"]) for e in requests], [1, 2, "denon"])
        lead = next(e for e in off if e.get("phase") == "lead")
        self.assertEqual(lead["switches"], ["off", "off"])
        self.assertGreater(lead["remaining_ms"], 0)
        self.assertLess(lead["elapsed_ms"], requests[-1]["elapsed_ms"])
        after_standby = off[off.index(requests[-1]) + 1 :]
        self.assertEqual(after_standby[0]["event"], "delivery")
        self.assertEqual([e["event"] for e in after_standby[-2:]], ["poll", "confirmed"])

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
        self.assertIn("uncertain", [e.get("outcome") for e in self.dial.history.events])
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
        change = self.dial.history.events[-1]
        self.assertEqual((change["event"], change["switch"], change["observed"]), ("blocked", 1, "on"))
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
        change = self.dial.history.events[-1]
        self.assertEqual((change["event"], change["switch"], change["observed"]), ("blocked", 2, "unknown"))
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
        self.assertEqual(self.dial.history.events[-2]["switches"], ["off", "unknown"])
        self.assertEqual(self.dial.history.events[-1]["event"], "blocked")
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
        requests = [e for e in self.dial.history.events if e.get("phase") == "request"]
        self.assertEqual([(e["attempt"], e["max_attempts"]) for e in requests], [(1, 2), (2, 2)])
        self.assertEqual(self.writes, [])
        self.assertIn("Retry off", str(self.dial.current["commands"]))
        # Cancel during a slow read. Its delayed result must not send a write.
        started = asyncio.Event()
        release = asyncio.Event()

        async def slow_read(_devices, _wifi, _connected):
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
        events = self.dial.history.events
        self.assertEqual((events[-2]["event"], events[-1]["event"]), ("cancelled", "delivery"))
        self.assertEqual(events[-1]["outcome"], "sent")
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
        events = list(self.dial.history.events)
        selection = next(i for i, e in enumerate(events) if e["run"] == 2)
        self.assertEqual(
            [(e["run"], e["event"]) for e in events[selection - 1 : selection + 3]],
            [(1, "replaced"), (2, "selected"), (1, "delivery"), (2, "poll")],
        )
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
        events = self.dial.history.events
        self.assertEqual((events[-2]["phase"], events[-1]["event"]), ("request", "cancelled"))
        self.assertNotIn("delivery", [e["event"] for e in events])
        self.assertEqual(self.ha.writes(), [])
        self.assertEqual(self.writes, [])

    async def test_lan_loss_during_scene_read_keeps_the_dial_offline(self):
        self.tv["on"] = False
        equipment = self.room.devices
        read = equipment._observe
        offline = asyncio.Event()

        async def lose_wifi(name, *args, **kwargs):
            reply = await read(name, *args, **kwargs)
            if name == "home_assistant":
                # The plugs answered, but the network went away before publication.
                await self.room.monitor.check(None)
                offline.set()
            return reply

        with patch.object(equipment, "_observe", lose_wifi):
            # A queued Denon poll must not start once the link is gone.
            async with equipment.locks["denon"]:
                await self.start()
                await asyncio.wait_for(offline.wait(), 6)
            await self.finish("blocked")
        self.assertEqual(equipment.readings(), {})
        self.assertIn("Resume updates", self.room.monitor.status()["message"])
        self.assertEqual(self.avr.reads, 0)
        self.assertEqual(self.dial.scene["reason"], "Room disconnected")
        await self.press(page="settings")
        self.assertEqual(self.dial.current["page"], "settings")
        await self.press(page="scenes")
        self.assertIn("Retry off", str(self.dial.current["commands"]))
        self.assertEqual(self.ha.writes(), [])
        self.assertEqual(self.writes, [])

    async def test_old_scene_tap_is_rejected_after_reconnecting_to_the_same_wifi(self):
        self.tv["on"] = False
        await self.press(page="scenes")
        old = self.dial.current
        await reconnect_wifi(self.room, tv=self.tv)
        fresh = await self.dial.frame(self.room.devices.readings())
        self.assertEqual(fresh["commands"], old["commands"])
        stale = await self.room.input({"gesture": "touch 233 233 233 233", "version": old["version"]}, False)
        self.assertEqual(stale.status, 409)
        self.assertIsNone(self.room.scene_task)

    async def test_reconnect_during_scene_tap_requires_a_new_press(self):
        self.tv["on"] = False
        exchange = self.dial.board.request

        async def reconnect(event):
            reply = await exchange(event)
            if "gesture" in event:
                await reconnect_wifi(self.room, tv=self.tv)
            return reply

        with patch.object(self.dial.board, "request", reconnect):
            await self.start()
        await self.finish("blocked")
        self.assertEqual(self.dial.scene["reason"], "Room disconnected")
        self.assertEqual(self.ha.requests, [])
        self.assertEqual(self.writes, [])
        await self.start()
        await self.finish("confirmed")
        self.assertEqual(len(self.ha.writes()), 2)
        self.assertEqual(self.writes, [STANDBY])

    async def test_lan_loss_during_write_does_not_resume_after_reconnect(self):
        await self.slow_shutdown()
        await self.room.monitor.check(None)
        self.ha.release.set()
        await self.finish("blocked")
        self.assertEqual(self.dial.scene["reason"], "Room disconnected")
        self.assertEqual(self.dial.history.events[-2]["event"], "disconnected")
        await reconnect_wifi(self.room, tv=self.tv)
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
        self.assertEqual(self.dial.history.events[-2]["phase"], "unavailable")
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
        sample = self.dial.history.events[-2]
        self.assertEqual((sample["phase"], sample["switch"]), ("unlinked", 2))
        self.assertEqual(self.ha.writes(), [])
        self.assertEqual(self.writes, [])
