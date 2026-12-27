"""Drive the live P4 with local readings. Record real Android TV frames and simulated IR calls."""

import asyncio
import json
import unittest
from unittest.mock import AsyncMock, patch

from aiohttp import web
from aiohttp.test_utils import TestServer
from aiowebostv import WebOsClient
from androidtvremote2 import AndroidTVRemote
from androidtvremote2.remotemessage_pb2 import RemoteDirection, RemoteKeyCode
from denon_peer import DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.emulator.wheel import LiveDial, input_event
from desktop.room_pc.equipment import controls, home_assistant, shield
from desktop.room_pc.equipment.lg import tv_reading
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.errors import Problem, SettingsError
from desktop.room_pc.paths import READER
from modules import android_tv
from modules.android_tv.tests.peer import AndroidTVPeer
from modules.lg_webos import Session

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
        self.create_connection = asyncio.get_running_loop().create_connection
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
            self.credentials = await attempt.finish("123ABC")
        self.profile.set("shield", {"host": "192.168.1.4"})
        self.host = app.Room(self.profile)
        self.host.active_wifi = lambda: WIFI
        self.host.monitor.wifi = WIFI
        self.addAsyncCleanup(self.host.close_watch, None)
        self.room = self.host.devices
        self.room.shield = await self.enterAsyncContext(
            android_tv.session(self.player_host, self.credentials)
        )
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
        return await self.host.dispatch(WIFI, action, shown)

    def assert_keys(self, *names):
        self.assertEqual(
            self.keys, [(RemoteKeyCode.Value("KEYCODE_" + key), RemoteDirection.SHORT) for key in names]
        )

    async def tap_remote(self, **event):
        frame = await self.dial.frame(self.room.readings())
        form = {"version": frame["version"], "revision": frame["handsets"]["revision"], **event}
        reply = await self.host.input(form, False)
        self.assertEqual(reply.status, 200, reply.text)
        return json.loads(reply.body)["message"]

    async def test_shield_handset_assignments(self):
        # Button ID, coordinates on the installed drawing, assignment and expected Android key.
        keys = (
            ("menu", 344, 235, "captions_toggle", "CAPTIONS"),
            ("voice", 344, 984, "app_menu", "MENU"),
            ("home", 344, 812, "settings", "SETTINGS"),
            ("rewind", 136, 1328, "previous", "MEDIA_PREVIOUS"),
            ("forward", 136, 984, "next", "MEDIA_NEXT"),
            ("toggle", 136, 1156, "pause", "MEDIA_PAUSE"),
            ("select", 240, 523, "play", "MEDIA_PLAY"),
        )
        choices = self.dial.settings["remotes"]
        choices["shield"].update(
            mode="ip_first",
            ir={"destination": "remote.closet", "device": "fixture", "commands": {"menu": "Toggle"}},
            overrides={
                button: {"action": {"action": "remote.key", "key": key}} for button, _, _, key, _ in keys
            },
        )
        self.dial.drive.write("remotes", choices)
        self.host.load_settings()
        self.dial = self.host.dial
        ir = self.enterContext(patch.object(app, "infrared", AsyncMock(return_value={"delivery": "sent"})))

        # The first press is the pictured Menu on the round dial. Use the full Webmin view for the rest.
        await self.tap_remote(gesture="touch 307 75 307 75")
        await self.tap_remote(gesture="touch 336 336 336 336")
        self.assert_keys()
        self.assertEqual(await self.tap_remote(gesture="touch 283 156 283 156"), "API sent")
        self.assertIn("shield / menu -> captions_toggle", self.dial.output[-1])
        for _, x, y, key, _ in keys[1:]:
            with self.subTest(key=key):
                self.assertEqual(await self.tap_remote(handset="shield", x=x, y=y), "API sent")
        expected = [code for *_, code in keys]
        self.assert_keys(*expected)

        # A stale app and a wake with no app both block captions, even with a saved IR command.
        self.app("example.other")
        self.assertEqual(await self.tap_remote(handset="shield", x=344, y=235), "Remote changed")
        self.power(False)
        self.power(True)
        self.room.last["shield"] = Sample(shield.reading(self.room.shield))
        self.assertEqual(await self.tap_remote(handset="shield", x=344, y=235), "No app reported")
        self.assertEqual(await self.tap_remote(handset="shield", x=344, y=812), "API sent")
        self.assert_keys(*expected, "SETTINGS")
        ir.assert_not_awaited()
        self.assertEqual(self.avr.zone_reads, 0)

    async def test_full_remote_rechecks_shield_before_ir(self):
        # This synthetic IR route is an explicit assignment, not a Shield capability.
        ir = self.enterContext(patch.object(app, "infrared", AsyncMock(return_value={"delivery": "sent"})))
        choices = self.dial.settings["remotes"]
        choices["shield"].update(
            mode="ip_first",
            ir={"destination": "remote.closet", "device": "fixture", "commands": {"toggle": "PlayPause"}},
        )
        self.dial.drive.write("remotes", choices)
        self.host.load_settings()
        self.dial = self.host.dial

        await self.tap_remote(gesture="touch 307 75 307 75")
        await self.tap_remote(gesture="touch 336 336 336 336")
        self.assert_keys()
        self.assertEqual(await self.tap_remote(gesture="touch 233 295 233 295"), "API sent")
        toggle = {"handset": "shield", "x": 136, "y": 1156}
        self.assertEqual(await self.tap_remote(**toggle), "API sent")
        self.assert_keys("DPAD_CENTER", "MEDIA_PLAY_PAUSE")

        # The client observed a change before the background monitor caught up.
        self.app("example.other")
        self.app(self.initial_app)
        self.assertEqual(await self.tap_remote(**toggle), "Remote changed")
        self.room.last["shield"] = Sample(shield.reading(self.room.shield))
        self.power(False)
        self.assertEqual(await self.tap_remote(**toggle), "Remote changed")
        self.protocol.connection_lost(None)
        self.room.shield = await self.enterAsyncContext(
            android_tv.session(self.player_host, self.credentials)
        )
        self.assertEqual(await self.tap_remote(**toggle), "Remote changed")
        ir.assert_not_awaited()
        self.assert_keys("DPAD_CENTER", "MEDIA_PLAY_PAUSE")

        # The new session can accept a fresh tap. A known offline target can
        # still use the user's explicit IR fallback on a subsequent tap.
        self.room.last["shield"] = Sample(shield.reading(self.room.shield))
        self.assertEqual(await self.tap_remote(**toggle), "API sent")
        self.room.shield = None
        self.room.last["shield"] = Sample({"error": "Offline"})
        self.assertEqual(await self.tap_remote(**toggle), "IR sent")
        ir.assert_awaited_once()
        self.assertEqual(ir.await_args.args[2]["command"], "PlayPause")
        self.assert_keys("DPAD_CENTER", "MEDIA_PLAY_PAUSE", "MEDIA_PLAY_PAUSE")
        self.assertEqual(self.avr.zone_reads, 0)

    async def test_scene_change_suspends_the_previous_player(self):
        initial = await self.dial.frame(self.room.readings())
        # Stop between selecting Roku and the scene worker's first poll.
        # The Denon can still confirm the original Shield input here.
        await self.press(page="scenes")
        self.assertIn("Shield", self.dial.current["navigation"])
        await self.press(gesture="touch 130 336 130 336")
        self.assertTrue(self.dial.pending_scene)
        self.assertEqual(self.dial.scene["id"], "roku")
        await self.press(usage=79)
        await self.press(gesture=CENTER)

        # A monitor refresh during the switch must not restore the old keys.
        self.room.last["tv"] = Sample({"on": True})
        await self.press(page="keypad")
        await self.press(local=True, gesture="touch 121 139 121 139")
        self.assert_keys()
        self.assertEqual(self.avr.zone_reads, 0)
        self.assertEqual(self.dial.current["navigation"], "No player")

        # Cancel restores the same readings and page as before the switch.
        del self.room.last["tv"]
        await self.press(page="scenes")
        await self.press(gesture=CENTER)
        self.assertIsNone(self.dial.pending_scene)
        await self.press(page="home")
        self.assertIn("Shield", self.dial.current["navigation"])
        # A Webmin key delayed since before the selection is still stale.
        late = await self.host.input({"version": initial["version"], "usage": 79}, False)
        self.assertEqual(late.status, 409)
        self.assert_keys()
        await self.press(usage=79)
        self.assert_keys("DPAD_RIGHT")

    async def test_returning_to_shield_does_not_restore_old_presses(self):
        initial = await self.dial.frame(self.room.readings())
        # A handheld changed inputs and returned before a delayed request arrived.
        for source in ("SAT/CBL", "MPLAY"):
            self.avr.source = source
            self.room.last["denon"] = Sample({"on": True, "input": source})
            restored = await self.dial.frame(self.room.readings())
        self.assertEqual(initial["commands"], restored["commands"])
        for event in (
            {"gesture": CENTER},
            {"usage": 79},
            {"handset": "shield", "revision": initial["handsets"]["revision"], "x": 136, "y": 1156},
        ):
            response = await self.host.input({"version": initial["version"], **event}, False)
            self.assertEqual(response.status, 409, (event, self.keys))
        self.assert_keys()
        self.assertEqual(self.avr.zone_reads, 0)
        fresh = await self.host.input({"version": restored["version"], "gesture": CENTER}, False)
        self.assertEqual(fresh.status, 200)
        self.assert_keys("MEDIA_PLAY_PAUSE")

    async def install_ir(self, *, roku=None, disc=None):
        # Shield already has its in-memory connection. Let aiohttp open real loopback sockets.
        self.connect.side_effect = self.create_connection

        async def send(request):
            body = await request.json()
            self.recorded_ir.append(body)
            if body["command"] == "Lost":
                request.transport.close()
            return web.json_response([])

        peer = web.Application()
        peer.router.add_post("/api/services/puck_ir/send_command", send)
        server = await self.enterAsyncContext(TestServer(peer))
        self.enterContext(
            patch.object(home_assistant, "saved_access", return_value=(str(server.make_url("/")), "fixture"))
        )
        if roku:
            target = {"destination": "infrared.closet", "device": "Streaming box", "commands": roku}
            self.dial.drive.write("roku_ir", target)
        if disc:
            self.dial.drive.write("remotes", {**self.dial.settings["remotes"], "disc": disc})
        self.host.load_settings()
        self.dial = self.host.dial
        if roku:
            self.assertEqual(self.dial.settings["roku_ir"], target)
        self.profile.data["home_assistant"] = {"origin": "http://fixture.invalid"}

    def select_input(self, source):
        self.avr.source = source
        self.room.last["denon"] = Sample({"on": True, "input": source})

    async def test_disc_keypad_follows_the_handset_and_current_input(self):
        commands = {"up": "Up", "select": "OK", "back": "Return", "home": "Player home", "top_menu": "Top"}
        disc = {
            "profile": "panasonic-n2qayb001206",
            "revision": 1,
            "mode": "ir_only",
            "ir": {"destination": "infrared.disc", "device": "UB420", "commands": commands},
        }
        await self.install_ir(roku={"up": "Box up"}, disc=disc)
        self.select_input("BD")
        await self.press(page="keypad")
        self.assertEqual(self.dial.current["navigation"], "Blu-ray / IR")
        self.assertEqual(self.dial.current["navigationKeys"], ["up", "select", "back", "home"])
        await self.press(usage=79)  # No Right command on the handset.
        self.assertEqual(self.avr.zone_reads, 0)
        self.assertEqual(await self.press(gesture=CENTER), "IR sent")
        for usage in (82, 41, 74):
            self.assertEqual(await self.press(usage=usage), "IR sent")
        self.assertEqual(
            self.recorded_ir,
            [
                {"entity_id": "infrared.disc", "device": "UB420", "command": name}
                for name in ("OK", "Up", "Return", "Player home")
            ],
        )
        self.avr.source = "SAT/CBL"
        with self.assertRaisesRegex(Problem, "input changed"):
            await self.press(usage=82)
        self.assertEqual(len(self.recorded_ir), 4)
        self.select_input("SAT/CBL")
        self.assertEqual(await self.press(usage=82), "IR sent")
        self.assertEqual(self.dial.current["navigationKeys"], ["up"])
        self.assertEqual(self.recorded_ir[-1]["command"], "Box up")
        self.assertEqual(self.recorded_ir[-1]["entity_id"], "infrared.closet")
        self.assert_keys()

    async def test_disc_keypad_ignores_disabled_and_reassigned_buttons(self):
        commands = {"up": "Lost", "home": "Menu", "back": "Old", "disc_menu": "Combined"}
        disc = {
            "profile": "panasonic-n2qaya000217",
            "revision": 1,
            "mode": "ip_first",
            "ir": {"destination": "infrared.closet", "device": "UB450", "commands": commands},
            "overrides": {
                "home": {"action": {"action": "remote.key", "key": "disc_menu"}},
                "back": {"unavailable": "Disabled"},
            },
        }
        await self.install_ir(disc=disc)
        self.select_input("BD")
        await self.press(usage=74)
        await self.press(usage=41)
        await self.press(gesture=CENTER)  # No inferred play/pause on Home.
        self.assertEqual(self.avr.zone_reads, 0)
        self.assertEqual(await self.press(usage=82), "IR uncertain")
        self.assertEqual(self.dial.current["navigationKeys"], ["up"])
        self.assertIn("Blu-ray IR uncertain", self.dial.output[-1])
        self.room.blocked.add("home_assistant")
        await self.press(usage=82)
        self.assertEqual(self.dial.current["navigation"], "No player")
        self.assertEqual(self.avr.zone_reads, 1)
        self.assertEqual([call["command"] for call in self.recorded_ir], ["Lost"])
        self.assert_keys()

    async def test_disc_transport_uses_only_the_explicit_commands(self):
        disc = {
            "profile": "panasonic-n2qayb001206",
            "revision": 1,
            "mode": "ip_first",
            "ir": {
                "destination": "infrared.disc",
                "device": "UB420",
                "commands": {"play": "Start", "pause": "Pause", "next": "Skip", "up": "Up"},
            },
        }
        pages = self.dial.settings["pages"]
        pages["home"]["center"] = "play"
        pages["keypad"]["transport"] = "pause"
        pages["shortcuts"] = [
            {"mods": ["ctrl"], "key": "1", "bind": "previous"},
            {"mods": ["ctrl"], "key": "2", "bind": "pause"},
            {"mods": ["ctrl"], "key": "3", "bind": "play/pause"},
        ]
        self.dial.drive.write("pages", pages)
        await self.install_ir(disc=disc)
        self.select_input("BD")
        await self.press(gesture="touch 55 233 55 233")  # Previous has no assignment.
        await self.press(modifier="ctrl", shift=False, usage=30)
        await self.press(modifier="ctrl", shift=False, usage=32)
        self.assertEqual(self.avr.zone_reads, 0)
        self.assertEqual(self.dial.current["navigationKeys"], ["up"])
        self.assertFalse(self.dial.current["castReady"])
        menu = json.loads((await self.host.buttons()).body)["devices"]["player"]
        self.assertEqual(menu["name"], "Player / Blu-ray")
        self.assertCountEqual(menu["keys"], ["play", "pause", "next", "up"])
        self.assertEqual(await self.press(gesture=CENTER), "IR sent")
        self.assertEqual(await self.press(gesture="touch 411 233 411 233"), "IR sent")
        await self.press(page="keypad")
        await self.press(gesture="touch 121 327 121 327")
        self.assertEqual(await self.press(gesture="touch 345 327 345 327"), "IR sent")
        self.assertEqual(await self.press(local=True, gesture="touch 233 411 233 411"), "IR sent")
        self.assertEqual(await self.press(modifier="ctrl", shift=False, usage=31), "IR sent")
        self.assertEqual(self.avr.zone_reads, 5)
        self.assertEqual(
            [call["command"] for call in self.recorded_ir], ["Start", "Skip", "Skip", "Pause", "Pause"]
        )
        self.assert_keys()

    async def test_disc_chapter_keys_without_navigation_or_toggle(self):
        disc = {
            "profile": "panasonic-n2qaya000217",
            "revision": 1,
            "mode": "ir_only",
            "ir": {
                "destination": "infrared.closet",
                "device": "UB450",
                "commands": {"previous": "Back chapter", "next": "Lost", "play": "Play", "pause": "Pause"},
            },
        }
        await self.install_ir(disc=disc)
        self.select_input("BD")
        await self.press(gesture=CENTER)  # Separate Play and Pause cannot implement a toggle.
        self.assertNotIn("Play / Pause", str(self.dial.current["commands"]))
        self.assertFalse(self.dial.current["castReady"])
        self.assertEqual(self.dial.current["navigationKeys"], [])
        await self.press(usage=82)
        self.assertEqual(await self.press(gesture="touch 55 233 55 233"), "IR sent")
        await self.press(page="keypad")
        await self.press(gesture="touch 233 411 233 411")
        self.assertEqual(await self.press(gesture="touch 345 327 345 327"), "IR uncertain")
        self.assertIn("Blu-ray IR uncertain", self.dial.output[-1])
        self.avr.source = "MPLAY"
        with self.assertRaisesRegex(Problem, "input changed"):
            await self.press(gesture="touch 345 327 345 327")
        self.assertEqual(self.avr.zone_reads, 3)
        self.assertEqual([call["command"] for call in self.recorded_ir], ["Back chapter", "Lost"])
        self.assert_keys()

    async def test_ip_only_disc_never_uses_saved_ir_or_roku_keys(self):
        disc = {
            "profile": "panasonic-n2qaya000217",
            "revision": 1,
            "mode": "ip_only",
            "ir": {"destination": "infrared.closet", "device": "UB450", "commands": {"up": "Up"}},
        }
        await self.install_ir(roku={"up": "Box up"}, disc=disc)
        self.select_input("BD")
        await self.press(usage=82)
        self.assertEqual(self.dial.current["navigation"], "No player")
        self.assertEqual(self.avr.zone_reads, 0)
        self.assertEqual(self.recorded_ir, [])
        self.assert_keys()

    async def test_roku_keypad_and_keyboard_use_saved_commands(self):
        commands = {
            "up": "Up",
            "down": "Down",
            "left": "Left",
            "right": "Right",
            "select": "OK",
            "back": "Return",
            "home": "Home",
        }
        await self.install_ir(roku=commands)
        self.select_input("SAT/CBL")
        await self.press(page="keypad")
        self.assertEqual(self.dial.current["navigation"], "Roku / IR")
        self.assertEqual(self.recorded_ir, [])
        for usage in (82, 81, 80, 79, 40, 41, 74):
            self.assertEqual(await self.press(usage=usage), "IR sent")
        for _ in range(2):
            self.assertEqual(await self.press(gesture="touch 345 233 345 233"), "IR sent")
        self.assertEqual(
            self.recorded_ir,
            [
                {"entity_id": "infrared.closet", "device": "Streaming box", "command": command}
                for command in [*commands.values(), "Right", "Right"]
            ],
        )
        self.assertEqual(self.avr.zone_reads, 9)
        self.assert_keys()

    async def test_roku_partial_mapping_and_lost_reply(self):
        await self.install_ir(roku={"up": "Lost"})
        self.select_input("SAT/CBL")
        await self.press(page="keypad")
        await self.press(usage=79)  # No Right command
        await self.press(gesture="touch 345 233 345 233")
        await self.press(gesture=CENTER)
        await self.press(gesture="touch 233 411 233 411")  # No playback
        self.assertEqual(self.avr.zone_reads, 0)
        self.assertEqual(await self.press(local=True, gesture="touch 233 139 233 139"), "IR uncertain")
        self.assertIn("Roku IR uncertain", self.dial.output[-1])
        self.room.blocked.add("home_assistant")
        await self.press(usage=82)
        self.assertEqual(self.dial.current["navigation"], "No player")
        self.assertEqual(self.avr.zone_reads, 1)
        self.assertEqual([call["command"] for call in self.recorded_ir], ["Lost"])
        self.assert_keys()

    async def test_roku_rechecks_input_and_emitter_before_send(self):
        await self.install_ir(roku={"up": "Up"})
        self.select_input("SAT/CBL")
        self.avr.source = "MPLAY"
        with self.assertRaisesRegex(Problem, "input changed"):
            await self.press(usage=82)
        self.select_input("SAT/CBL")

        async def reconnect():
            self.profile.data["home_assistant"] = {"origin": "http://replaced.invalid"}

        self.avr.before_reply = reconnect
        with self.assertRaisesRegex(Problem, "Home Assistant changed"):
            await self.press(usage=82)

        async def disconnect():
            self.host.active_wifi = lambda: None

        self.avr.before_reply = disconnect
        with self.assertRaisesRegex(Problem, "Refresh the room"):
            await self.press(usage=82)
        self.assertEqual(self.recorded_ir, [])
        self.assert_keys()

    async def test_source_changes_between_polls(self):
        await self.install_ir(roku={"select": "OK"})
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

    async def test_lg_switch_during_player_key(self):
        self.dial.settings["scenes"][1]["ensure"] = {"tv.input": "HDMI2"}
        # Start the emulator before taking the five-second route samples.
        await self.dial.frame(self.room.readings())
        client = WebOsClient("tv.invalid", "saved")
        self.enterContext(patch.object(client, "is_connected", return_value=True))
        client.tv_state.channels = []
        await client.set_power_state({"state": "Active"})
        await client.set_inputs_state([{"appId": "external.av", "id": "HDMI2", "label": "Receiver"}])
        await client.set_current_app_state("external.av")
        self.room.tv = Session(client)

        def monitor_tick():
            self.room.last["tv"] = Sample(tv_reading(self.room.tv.snapshot()))
            self.room.last["denon"] = Sample({"on": True, "input": self.avr.source})

        monitor_tick()

        # webOS changed while the Denon was replying. The next monitor tick
        # has not yet published the new foreground app.
        async def open_tv_app():
            await client.set_current_app_state("example.player")

        self.avr.before_reply = open_tv_app
        with self.assertRaisesRegex(Problem, "selection changed"):
            await self.press(gesture=CENTER)
        self.assertTrue(self.actions[-1]["check_tv_input"])
        self.assert_keys()
        self.assertEqual(self.room.last["tv"].value["input_id"], "HDMI2")
        self.assertIn("Player key skipped", self.dial.output[-1])

        # The dial follows the app immediately. Returning to HDMI needs a fresh press.
        self.avr.before_reply = None
        await self.press(usage=79)
        self.assertEqual(self.dial.current["navigation"], "No player")
        self.assertEqual(self.avr.zone_reads, 1)
        await client.set_current_app_state("external.av")
        monitor_tick()
        frame = await self.dial.frame(self.room.readings())
        self.assertIn("Shield", frame["navigation"])
        self.assert_keys()

        # A replacement subscription can report identical values.
        async def reconnect():
            self.room.tv = Session(client)

        self.avr.before_reply = reconnect
        with self.assertRaisesRegex(Problem, "selection changed"):
            await self.press(usage=79)
        self.assert_keys()
        self.assertEqual(self.avr.zone_reads, 2)
        self.avr.before_reply = None
        await self.press(usage=79)
        self.assert_keys("DPAD_RIGHT")

    async def test_input_age_during_a_press(self):
        self.dial.settings["scenes"][1]["ensure"] = {"tv.input": "HDMI2"}
        await self.dial.frame(self.room.readings())
        self.room.last["tv"] = Sample({"on": True, "input_id": "HDMI2"})
        self.room.last["denon"] = Sample({"on": True, "input": "MPLAY"})
        seen = self.room.readings()
        await self.dial.frame(seen)

        # The displayed zone just aged out. Its dedicated read still
        # confirms MPLAY, so this is not a handheld input change.
        self.room.last["denon"].received -= 6
        await self.dial.apply(seen, input_event({"usage": 79}, False), self.dispatch)
        self.assert_keys("DPAD_RIGHT")

        async def expire_tv():
            self.room.last["tv"].received -= 6

        self.avr.before_reply = expire_tv
        with self.assertRaisesRegex(Problem, "selection changed"):
            await self.press(usage=79)
        self.assertEqual(self.avr.zone_reads, 2)
        self.assert_keys("DPAD_RIGHT")

        # Without the TV goal, the same expiry cannot veto the zone check.
        del self.dial.settings["scenes"][1]["ensure"]
        self.dial.current = None
        self.room.last["tv"] = Sample({"on": True, "input_id": "HDMI2"})
        await self.press(usage=79)
        self.assertEqual(self.avr.zone_reads, 3)
        self.assert_keys("DPAD_RIGHT", "DPAD_RIGHT")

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
            await self.host.dispatch(WIFI, self.actions[0], shown)
        await self.press(usage=79)  # Unverified IR
        self.assertEqual(len(self.actions), 1)
        room.last["denon"] = Sample({"on": True, "input": "CBL/SAT"}, received=0)
        await self.press(usage=79)
        room.last["denon"] = Sample(shown["denon"])
        room.last["tv"] = Sample({"on": False})
        await self.press(usage=79)
        room.last.pop("tv")
        room.last["shield"] = Sample({"error": "disconnected"})
        await self.press(usage=79)
        self.assertEqual(len(self.actions), 1)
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
