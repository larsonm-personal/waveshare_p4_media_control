"""Drive the live P4 with local readings. Record real Android TV frames and simulated IR calls."""

import asyncio
import unittest
from unittest.mock import patch

from androidtvremote2 import AndroidTVRemote
from androidtvremote2.remotemessage_pb2 import RemoteDirection, RemoteKeyCode
from denon_peer import DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.emulator.wheel import LiveDial, input_event
from desktop.room_pc.equipment import controls, shield
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.errors import Problem, SettingsError
from desktop.room_pc.paths import READER
from modules import android_tv
from modules.android_tv.tests.peer import AndroidTVPeer

CENTER = "touch 233 233 233 233"


class RouteReceiver(DenonPeer):
    """Let a handheld or the player change state before the zone reply arrives."""

    def __init__(self):
        super().__init__()
        self.zone_reads = 0
        self.before_reply = None

    async def handle(self, request):
        response = await super().handle(request)
        if request.path == "/goform/AppCommand.xml":
            self.zone_reads += 1
            if self.before_reply:
                await self.before_reply()
        return response


@unittest.skipUnless(IMAGE.is_file() and READER.is_file(), "Build the live P4 and puck_receiver first")
class NavigationTests(AndroidTVPeer, RoomTest):
    async def asyncSetUp(self):
        await super().asyncSetUp()
        self.avr = RouteReceiver()
        host = await self.avr.serve(self)
        self.enterContext(patch.object(controls, "address", return_value=host))
        self.profile.set("denon", {"host": "192.168.1.10", "model": self.avr.model})
        # Use the installed Android TV client with an in-memory peer.
        with (
            patch.object(AndroidTVRemote, "async_start_pairing"),
            patch.object(AndroidTVRemote, "async_finish_pairing"),
        ):
            attempt = await android_tv.begin_pairing(self.player_host)
            credentials = await attempt.finish("123ABC")
        self.profile.set("shield", {"host": "192.168.1.4"})
        self.host = app.Room(self.profile)
        self.host.active_wifi = lambda: WIFI
        self.host.monitor.wifi = WIFI
        self.addAsyncCleanup(self.host.close_watch, None)
        self.room = self.host.devices
        self.room.shield = await self.enterAsyncContext(android_tv.session(self.player_host, credentials))
        self.room.last["shield"] = Sample(shield.reading(self.room.shield))
        self.room.last["denon"] = Sample({"on": True, "input": "MPLAY"})
        self.dial = self.host.dial
        self.actions = []
        self.recorded_ir = []

    async def press(self, local=False, **form):
        seen = self.room.readings()
        await self.dial.frame(seen)
        return await self.dial.apply(seen, input_event(form, local), self.dispatch)

    async def dispatch(self, action, shown):
        self.actions.append(action)
        if action["device"] == "roku":
            self.assertTrue(shown["roku"]["ir_ready"])
            self.recorded_ir.append(action["key"])
            return "Recorded IR"
        return await self.host.dispatch(action, shown)

    def assert_keys(self, *names):
        self.assertEqual(
            self.keys, [(RemoteKeyCode.Value("KEYCODE_" + key), RemoteDirection.SHORT) for key in names]
        )

    async def test_source_changes_between_polls(self):
        # The handheld moved to Roku while the dial still shows the Shield.
        frame = await self.dial.frame(self.room.readings())
        self.assertIn("Shield", frame["navigation"])
        self.avr.source = "SAT/CBL"
        with self.assertRaisesRegex(Problem, "input changed"):
            await self.press(gesture=CENTER)
        self.assertIn("Player key skipped. Denon input changed", self.dial.output[-1])
        self.assertEqual(self.room.readings()["denon"]["input"], "SAT/CBL")
        self.assertEqual(self.avr.zone_reads, 1)
        self.assertEqual(self.recorded_ir, [])
        self.assert_keys()

        # Returning to Shield must not release the old tap.
        self.avr.source = "MPLAY"
        self.room.last["denon"] = Sample({"on": True, "input": self.avr.source})
        frame = await self.dial.frame(self.room.readings())
        self.assert_keys()

        # The browser asks for the pixels as soon as it shows the new controls.
        panel = asyncio.create_task(self.dial.panel())
        await asyncio.sleep(0)
        self.assertFalse(panel.done())
        response = await self.host.input({"gesture": CENTER, "version": frame["version"]}, True)
        self.assertEqual(len(await panel), 466 * 466 * 2)
        self.assertEqual(response.status, 200, response.text)
        self.assert_keys("MEDIA_PLAY_PAUSE")
        self.assertIn("Sent Play/Pause to Shield via Android TV Remote", self.dial.output[-1])
        self.assertEqual(self.avr.zone_reads, 2)
        self.assertEqual(self.avr.reads, 0)
        self.assertEqual(self.avr.writes, [])

    async def test_media_keys_use_the_displayed_app(self):
        frame = await self.dial.frame(self.room.readings())
        self.assertIn("Play / Pause", str(frame["commands"]))
        await self.press(gesture="touch 55 233 55 233")
        await self.press(gesture="touch 411 233 411 233")
        for key in ("play", "pause"):
            self.dial.settings["pages"]["home"]["center"] = key
            self.dial.current = None
            await self.press(gesture=CENTER)
            self.assertNotIn("Play / Pause", str(self.dial.current["commands"]))
        self.assertEqual(self.avr.zone_reads, 4)
        self.assertEqual(self.avr.identifications, 4)
        self.assertEqual(self.avr.writes, [])
        self.assert_keys("MEDIA_PREVIOUS", "MEDIA_NEXT", "MEDIA_PLAY", "MEDIA_PAUSE")

        # Foreground package missing after wake. Navigation remains independent.
        self.power(False)
        self.power(True)
        self.room.last["shield"] = Sample(shield.reading(self.room.shield))
        await self.press(gesture=CENTER)
        self.assertEqual(self.avr.zone_reads, 4)
        await self.press(usage=82)
        self.assert_keys("MEDIA_PREVIOUS", "MEDIA_NEXT", "MEDIA_PLAY", "MEDIA_PAUSE", "DPAD_UP")

    async def test_player_changes_during_input_check(self):
        async def change_app():
            self.app("example.other")
            self.app(self.initial_app)

        self.avr.before_reply = change_app
        with self.assertRaisesRegex(Problem, "app changed"):
            await self.press(usage=79)

        async def disconnect():
            self.protocol.connection_lost(None)

        self.room.last["shield"] = Sample(shield.reading(self.room.shield))
        self.avr.before_reply = disconnect
        with self.assertRaisesRegex(Problem, "Shield unavailable"):
            await self.press(gesture=CENTER)
        self.assertEqual(self.avr.zone_reads, 2)
        self.assert_keys()

    async def test_late_input_and_direct_remote(self):
        release = asyncio.Event()
        self.avr.before_reply = release.wait
        try:
            with self.assertRaisesRegex(Problem, "timed out"):
                await self.press(usage=79)
        finally:
            release.set()
        self.assertIn("Denon input check timed out", self.dial.output[-1])
        self.assertEqual(self.avr.zone_reads, 1)
        self.assert_keys()
        self.avr.online = False
        with self.assertRaisesRegex(Problem, "Denon"):
            await self.press(gesture=CENTER)
        self.assert_keys()

        # A direct Shield card is an explicit destination, even without a receiver.
        self.room.last.pop("denon")
        await self.press(remote="shield", key="back")
        self.assert_keys("BACK")
        self.assertEqual(self.avr.zone_reads, 1)

    async def test_player_keys(self):
        room, dial = self.room, self.dial
        frame = await dial.frame(room.readings())
        self.assertEqual(frame["navigation"], "Shield / Android TV Remote")
        self.assertEqual(frame["page"], "home")
        self.assertTrue(frame["follow"])
        self.assertIn("Shield via Android TV Remote", await self.press(usage=79))
        first = self.actions[-1]
        self.assertTrue(first["routed"])
        home = await dial.panel()
        await self.press(page="keypad")
        self.assertNotEqual(home, await dial.panel())
        self.assertIn("Done  /  Shield", str(dial.current["commands"]))
        await self.press(local=True, gesture="touch 121 139 121 139")  # Physical Back
        await self.press(gesture="touch 345 139 345 139")  # Webmin Home
        self.assertEqual(dial.page, "keypad")
        await self.press(gesture="touch 233 55 233 55")
        self.assertEqual(dial.page, "home")
        await self.press(page="scenes")
        await self.press(usage=82)
        await self.press(usage=41)
        self.assertEqual(dial.page, "home")
        self.assertEqual(len(self.actions), 3)

        # A setting round-trips through the live USB file and a fresh firmware config.
        await self.press(follow=False)
        self.assertIn('"keyboard": "off"', (self.profile.usb / "pages/keypad.jsonc").read_text())
        self.assertEqual(LiveDial(self.profile).settings["pages"]["keypad"]["keyboard"], "off")
        dial.current = None
        await self.press(usage=79)
        self.assertFalse(dial.current["follow"])
        self.assertEqual(len(self.actions), 3)
        await self.press(follow=True)

        # Two presets may share a player. Never disambiguate by file order.
        other = dial.settings["scenes"][0]
        other.update(input="Media Player", playback="shield")
        dial.current = None
        await self.press(usage=88)
        self.assertEqual(len(self.actions), 4)
        other["playback"] = "disc"
        dial.current = None
        await self.press(usage=79)
        self.assertEqual(dial.current["navigation"], "No player")
        self.assertEqual(len(self.actions), 4)
        other["input"] = "Blu-ray"
        dial.current = None
        await self.press(usage=80)

        self.assert_keys("DPAD_RIGHT", "BACK", "HOME", "DPAD_CENTER", "DPAD_LEFT")
        self.assertEqual(self.avr.zone_reads, 5)

    async def test_changed_and_missing_routes(self):
        room = self.room
        shown = room.readings()
        await self.press(usage=79)
        # A handheld override during a board round trip must cancel even a valid old tap.
        room.last["denon"] = Sample({"on": True, "input": "CBL/SAT"})
        with self.assertRaises(Problem):
            await controls.send(room, WIFI, self.actions[0], shown)
        await self.press(usage=79)  # Unverified IR
        self.assertEqual(len(self.actions), 1)
        room.last["roku"] = Sample({"ir_ready": True})
        for usage in (82, 81, 80, 79, 40, 41, 74):
            await self.press(usage=usage)
        self.assertEqual(self.recorded_ir, ["up", "down", "left", "right", "select", "back", "home"])
        room.last["denon"] = Sample({"on": True, "input": "CBL/SAT"}, received=0)
        await self.press(usage=79)
        room.last["denon"] = Sample(shown["denon"])
        room.last["tv"] = Sample({"on": False})
        await self.press(usage=79)
        room.last.pop("tv")
        room.last["shield"] = Sample({"error": "disconnected"})
        await self.press(usage=79)
        self.assertEqual(len(self.actions), 8)
        room.last["shield"] = Sample(shown["shield"])
        room.shield = None
        with self.assertRaises(Problem):
            await self.press(usage=79)
        self.assert_keys("DPAD_RIGHT")


class PlayerInputTests(unittest.TestCase):
    def test_invalid_key_forms(self):
        for invalid in (
            {"usage": 4},
            {"usage": "79"},
            {"follow": 1},
            {"usage": 79, "modifier": "meta", "shift": False},
            {"usage": 79, "modifier": "ctrl", "shift": 1},
            {"usage": 79, "shift": True},
            {"usage": 224, "modifier": "alt", "shift": False},
        ):
            with self.assertRaises(SettingsError):
                input_event(invalid, False)
