"""Real installed artwork and P4 routing, with only local device peers."""

import asyncio
import json
import unittest
from copy import deepcopy
from types import SimpleNamespace
from unittest.mock import AsyncMock, call, patch

from aiohttp import web
from aiohttp.test_utils import TestServer
from aiowebostv import WebOsClient, WebOsTvCommandError
from denon_peer import CABLE, DISC, MEDIUM, MENU, OFF, DenonPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import controls, devices, home_assistant
from desktop.room_pc.equipment.lg import tv_reading
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.storage import handsets
from desktop.room_pc.storage.usb_files import UsbFiles
from modules.lg_webos import Reading, Session


@unittest.skipUnless(IMAGE.is_file(), "Build the live P4 first")
class HandsetTests(RoomTest):
    async def asyncSetUp(self):
        self.calls = []
        server_app = web.Application()
        server_app.router.add_post("/api/services/{service}/send_command", self.send)
        server = TestServer(server_app)
        await server.start_server()
        self.addAsyncCleanup(server.close)
        self.enterContext(
            patch.object(home_assistant, "saved_access", return_value=(str(server.make_url("/")), "fixture"))
        )
        self.profile.set("tv", {"host": "192.168.1.7"})
        self.peer = DenonPeer()
        self.host = await self.peer.serve(self)
        self.profile.set("denon", {"host": "192.168.1.9", "model": self.peer.model})
        self.enterContext(patch.object(controls, "address", return_value=self.host))
        drive = UsbFiles(self.profile)
        choices = drive.settings["remotes"]
        choices["tv"].update(
            mode="ip_first",
            ir={
                "destination": "remote.room",
                "device": "LG",
                "commands": {"home": "Home", "guide": "Guide", "heart": "Custom", "ai": "Previous"},
            },
            overrides={
                "heart": {"action": {"action": "remote.ir"}},
                "ai": {"action": {"action": "tv.input", "value": "HDMI3"}},
                "volume_up": {"action": {"action": "receiver.volume", "key": "volume_up"}},
            },
        )
        choices["disc"] = {
            "profile": "panasonic-n2qayb001206",
            "revision": 1,
            "mode": "ir_only",
            "ir": {"destination": "infrared.closet", "device": "disc", "commands": {"play": "play"}},
        }
        drive.write("remotes", choices)
        self.room = app.Room(self.profile)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.room.active_wifi = lambda: WIFI
        self.profile.data["home_assistant"] = {"origin": "http://fixture.invalid"}
        self.devices = self.room.devices
        self.dial = self.room.dial
        self.revision = handsets.revision(self.dial)
        self.tv = SimpleNamespace(
            available_keys=("home",),
            inputs={},
            press=AsyncMock(return_value=True),
            connected=True,
            snapshot=lambda: Reading(None, "Active", True),
        )
        self.devices.tv = self.tv

    async def send(self, request):
        body = await request.json()
        self.calls.append((request.match_info["service"], body))
        if body["command"] == "Next chapter":
            request.transport.close()
        return web.json_response([])

    def key_center(self, role, button):
        choice = self.dial.settings["remotes"][role]
        path = self.dial.handsets / choice["profile"] / "profile.jsonc"
        profile = json.loads(
            "\n".join(line for line in path.read_text().splitlines() if not line.strip().startswith("//"))
        )
        points = next(key["polygon"] for key in profile["buttons"] if key["id"] == button)
        return tuple(sum(axis) / len(axis) for axis in zip(*points, strict=True))

    def sample_tv(self):
        tv = self.devices.tv
        self.devices.last["tv"] = Sample(tv_reading(tv.snapshot()) if tv else {"error": "Offline"})

    async def displayed_version(self):
        self.sample_tv()
        shown = await self.dial.frame(self.devices.readings())
        # Cold boot can outlast the TV input reading. The test peer has no poller.
        self.sample_tv()
        return shown["version"]

    async def tap(self, role, button, **other):
        x, y = self.key_center(role, button)
        result = await self.room.input(
            {
                "handset": role,
                "revision": self.revision,
                "x": x,
                "y": y,
                "version": await self.displayed_version(),
                **other,
            },
            False,
        )
        if result.status != 200:
            return result.status
        data = json.loads(result.body)
        self.assertIn(data["message"], str(data["dial"]["output"]))
        return data["message"]

    async def input(self, form, *, physical=False):
        response = await self.room.input({"version": await self.displayed_version(), **form}, physical)
        self.assertEqual(response.status, 200, response.text)
        return json.loads(response.body)

    async def gesture(self, value, *, physical=False):
        return await self.input({"gesture": value}, physical=physical)

    def image(self):
        return next(item for item in self.dial.current["commands"] if item[0] == "handset")

    async def shortcut(self):
        result = await self.input({"modifier": "ctrl", "shift": False, "usage": 11})
        return result["message"]

    async def test_choose_an_installed_key_on_the_puck(self):
        def labels():
            return [item[4] for item in self.dial.current["commands"] if item[0] == "text"]

        first = "touch 233 143 233 143"
        await self.input({"page": "shortcuts"})
        await self.gesture(first)  # Add
        await self.gesture(first)  # Listen
        await self.shortcut()  # Capture Ctrl + H
        await self.gesture("turn -3")
        self.assertIn("LG TV keys", labels())
        await self.gesture("touch 233 323 233 323", physical=True)
        self.assertIn("Custom key (heart)", labels())
        self.assertIn("IR Custom", labels())
        await self.gesture(first, physical=True)
        self.assertIn("tv / heart - IR Custom", labels())
        await self.gesture("touch 233 263 233 263")
        self.assertEqual(
            self.dial.settings["pages"]["shortcuts"],
            [
                {
                    "key": "h",
                    "mods": ["ctrl"],
                    "bind": {"action": "handset.press", "role": "tv", "button": "heart"},
                }
            ],
        )
        self.assertEqual(self.calls, [])
        self.tv.press.assert_not_awaited()

    async def test_favorites_resolves_the_installed_tv_key(self):
        pages = self.dial.settings["pages"]
        pages["home"]["right"] = {"action": "page.open", "page": "favorites"}
        pages["favorites"]["right"] = {"action": "handset.press", "role": "tv", "button": "home"}
        right = "touch 411 233 411 233"
        await self.gesture(right, physical=True)
        self.assertEqual(self.dial.page, "favorites")
        self.tv.press.assert_not_awaited()
        self.assertEqual((await self.gesture(right))["message"], "API sent")
        self.tv.press.assert_awaited_once_with("home")
        self.assertEqual(self.calls, [])

    async def test_same_home_position_dispatches_only_the_observed_source_binding(self):
        home = self.dial.settings["pages"]["home"]
        home["right"] = {"action": "handset.press", "role": "tv", "button": "heart"}
        home["by_scene"] = {"disc": {"right": {"action": "handset.press", "role": "disc", "button": "play"}}}

        for source in ("MPLAY", "BD", "MPLAY"):
            self.devices.last["denon"] = Sample({"on": True, "db": -45, "muted": False, "input": source})
            response = await self.gesture("touch 411 233 411 233", physical=source == "BD")
            self.assertEqual(response["message"], "IR sent")
        self.assertEqual([body["command"] for _, body in self.calls], ["Custom", "play", "Custom"])

    async def test_named_key_follows_the_picture_and_never_replays(self):
        self.sample_tv()
        menu = json.loads((await self.room.buttons()).body)
        keys = {key["button"]: key for key in menu["devices"]["handsets"]["tv"]}
        self.assertEqual(keys["heart"]["assignment"], "IR Custom")
        self.assertNotIn("netflix", keys)
        self.assertNotIn("power", keys)
        pages = menu["pages"]
        heart = {"action": "handset.press", "role": "tv", "button": "heart"}
        pages["home"]["right"] = heart
        pages["shortcuts"] = [{"mods": ["ctrl"], "key": "h", "bind": heart}]
        draft = {"revision": menu["revision"], "action": "preview", "draft": json.dumps(pages)}
        preview = await self.room.buttons(draft)
        self.assertEqual(preview.status, 200, preview.text)
        self.assertIn("heart", preview.text)
        draft["action"] = "apply"
        self.assertEqual((await self.room.buttons(draft)).status, 200)
        self.assertEqual(self.calls, [])
        ring = "touch 411 233 411 233"
        self.assertEqual((await self.gesture(ring, physical=True))["message"], "IR sent")
        self.assertEqual(await self.shortcut(), "IR sent")
        self.assertEqual(await self.tap("tv", "heart"), "IR sent")
        self.assertEqual([body["command"] for _, body in self.calls], ["Custom"] * 3)

        # Replace the installed assignment only. Neither saved binding changes.
        draft["revision"] = self.room.button_revision()
        previous = handsets.selection(self.dial.settings)
        selected = deepcopy(previous)
        selected["remotes"]["tv"]["overrides"]["heart"] = {"action": {"action": "remote.key", "key": "home"}}
        saved = await self.room.remote_settings({"previous": previous, "selected": selected}, None)
        self.assertEqual(saved.status, 200, saved.text)
        self.revision = handsets.revision(self.dial)
        self.assertEqual((await self.room.buttons(draft)).status, 409)
        menu = json.loads((await self.room.buttons()).body)
        self.assertEqual(menu["pages"], pages)
        updated = next(key for key in menu["devices"]["handsets"]["tv"] if key["button"] == "heart")
        self.assertEqual(updated["assignment"], "home / IR Custom")
        self.assertEqual((await self.gesture(ring))["message"], "API sent")
        self.assertEqual(await self.shortcut(), "API sent")
        self.assertEqual(await self.tap("tv", "heart"), "API sent")
        self.assertEqual(self.tv.press.await_args_list, [call("home")] * 3)

        self.tv.press.side_effect = TimeoutError
        self.assertEqual(await self.shortcut(), "API uncertain")
        self.assertEqual(self.tv.press.await_count, 4)
        self.assertEqual(len(self.calls), 3)
        self.devices.tv = None
        self.assertEqual(await self.shortcut(), "IR sent")
        self.assertEqual(len(self.calls), 4)
        self.assertEqual(self.calls[-1][1]["command"], "Custom")

    async def test_named_key_blocks_unavailable_and_changed_targets(self):
        def key(button):
            return {"action": "handset.press", "role": "tv", "button": button}

        pages = deepcopy(self.dial.settings["pages"])
        pages["home"].update(top=key("power"), right=key("netflix"), left=key("missing_key"))
        pages["shortcuts"] = [{"mods": ["ctrl"], "key": "h", "bind": key("heart")}]
        self.dial.drive.write("pages", pages)
        for point, reason in (
            ("233 48", "Key disabled"),
            ("411 233", "Key hidden or missing"),
            ("55 233", "Key hidden or missing"),
        ):
            sent = await self.gesture(f"touch {point} {point}")
            self.assertEqual(sent["message"], reason)
            self.assertIn(reason, sent["dial"]["output"][-1])

        replacement = deepcopy(self.dial.settings["remotes"])
        replacement["tv"]["overrides"]["heart"] = {"action": {"action": "remote.key", "key": "home"}}
        changed_pack = self.dial.prepare_remotes(replacement)
        request = self.dial.board.request

        async def change_profile(event):
            result = await request(event)
            if result.get("handset_press"):
                self.assertEqual(result["handset_press"], "tv")
                self.dial.board.remotes = changed_pack
            return result

        with patch.object(self.dial.board, "request", change_profile):
            self.assertEqual(await self.shortcut(), "Remote changed")
        self.assertEqual(self.calls, [])
        self.tv.press.assert_not_awaited()

    async def test_named_key_respects_the_receiver_ceiling(self):
        pages = deepcopy(self.dial.settings["pages"])
        up = {"action": "handset.press", "role": "tv", "button": "volume_up"}
        pages["shortcuts"] = [{"mods": ["ctrl"], "key": "h", "bind": up}]
        self.dial.drive.write("pages", pages)
        self.peer.muted = False
        self.dial.drive.write("volume_ceiling_db", self.peer.db + 0.5)
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        self.assertEqual(await self.shortcut(), "API sent")
        self.assertEqual(self.peer.db, self.dial.settings["volume_ceiling_db"])
        self.assertEqual(await self.shortcut(), "Check volume limit")
        self.assertEqual(len(self.peer.writes), 1)
        self.tv.press.assert_not_awaited()
        self.assertEqual(self.calls, [])

    async def test_same_key_on_panel_webmin_and_dialog(self):
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 130 336 130")
        x, y = self.key_center("tv", "home")
        for scale in (1, 1.5, 2):
            with self.subTest(scale=scale):
                # Reposition from the phone. The puck may clamp this to fit its bezel.
                view = {"scale": scale, "x": x / 480, "y": y / 2050}
                await self.dial.set_view("tv", view, self.devices.readings())
                left, top, width = self.image()[1:4]
                self.assertEqual(width, 450 * scale)
                point = f"{round(left + x * width / 480)} {round(top + y * width / 480)}"
                unpressed = await self.dial.panel()
                for physical in (True, False):
                    self.tv.press.reset_mock()
                    reads = self.dial.current["board"]["touches"]
                    sent = await self.gesture(f"touch {point} {point}", physical=physical)
                    self.assertEqual(sent["message"], "API sent")
                    self.tv.press.assert_awaited_once_with("home")
                    self.assertEqual(sent["dial"]["board"]["touches"] - reads, 2 if physical else 0)
                    self.assertTrue(self.image()[6])
                    self.assertTrue(unpressed != await self.dial.panel())
                self.tv.press.reset_mock()
                self.assertEqual(await self.tap("tv", "home"), "API sent")
                self.tv.press.assert_awaited_once_with("home")
                # A reading after feedback expires removes the same outline and toast.
                self.dial.notice_until = 1
                await self.dial.frame(self.devices.readings())
                self.assertFalse(self.image()[6])
                self.assertTrue(unpressed == await self.dial.panel())
        self.assertEqual(self.calls, [])

    async def test_shield_zoom_tracks_the_smallest_button(self):
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 336 336 336")
        # The D-pad's shortest span is 120 of 480 units, so 58 px needs a 232 px face.
        self.assertEqual(self.image()[1:4], [117, 42, 232])
        # The first and last visible keys span y=162..1401. The hidden app
        # and the rest of the 2270-unit casing add no scroll travel.
        self.assertEqual(self.image()[8], [117, 117, -244, 42, 48])
        await self.gesture("turn 6", physical=True)
        self.assertEqual(self.image()[2], -244)
        await self.gesture("turn 1")
        self.assertEqual(self.image()[2], -244)
        thumb = next(item for item in self.dial.current["commands"] if item[0] == "thumb")
        self.assertEqual(thumb[2], 156 + thumb[5])
        await self.gesture("turn -6")
        self.assertEqual(self.image()[2], 42)
        await self.gesture("touch 165 316 300 220", physical=True)
        self.assertEqual(self.image()[1:3], [117, -54])
        for width in (348, 464, 232):
            await self.gesture("touch 329 77 329 77")
            self.assertEqual(self.image()[1], (466 - width) // 2)
            self.assertEqual(self.image()[3], width)
        # The D-pad center stays aligned with OK after panning and zooming.
        sent = await self.gesture("touch 233 199 233 199", physical=True)
        self.assertEqual(sent["message"], "API unavailable")
        self.assertIn("shield / select", sent["dial"]["output"][-1])
        self.assertTrue(self.image()[6])
        self.assertEqual(self.calls, [])

    async def test_viewer_overlays_block_the_keys_underneath(self):
        pages = deepcopy(self.dial.settings["pages"])
        regions = pages["handset"]["regions"]
        regions["header_height"] = 132
        regions["track"]["center"] = [-170, 0]
        regions["feedback"]["center"] = [0, 0]
        self.dial.drive.write("pages", pages)
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 336 336 336")

        # At 2x the D-pad sits under the header (Up), track (Left) and feedback (OK).
        view = {"scale": 2, "x": 0.5, "y": 523 / 2270}
        await self.dial.set_view("shield", view, self.devices.readings())
        self.assertEqual(self.image()[1:4], [1, -272, 464])
        for point in ("233 90", "63 233"):
            self.assertFalse((await self.gesture(f"touch {point} {point}"))["message"])
            self.assertFalse(self.image()[6])
        press = "touch 233 233 233 233"
        sent = await self.gesture(press)
        self.assertEqual(sent["message"], "API unavailable")
        self.assertTrue(self.image()[6])
        # A tap ending just inside the banner and a tap starting there both dismiss it.
        self.assertFalse((await self.gesture("touch 233 208 233 214"))["message"])
        self.assertFalse(self.image()[6])
        self.assertEqual((await self.gesture(press))["message"], "API unavailable")
        self.assertFalse((await self.gesture(press, physical=True))["message"])
        self.assertFalse(self.image()[6])
        self.assertEqual(self.calls, [])

    async def test_custom_size_only_shrinks_spacious_remotes(self):
        self.dial.drive.write("display", {**self.dial.settings["display"], "remote_min_button_px": 72})
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 336 336 336")
        self.assertEqual(self.image()[1:4], [89, 23, 288])
        await self.gesture("touch 137 77 137 77")
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 130 130 130 130")
        self.assertEqual(self.image()[1:4], [-1, 27, 466])

    async def test_scrolled_artwork_survives_reversals(self):
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 130 336 130")
        initial = await self.dial.panel()
        await self.gesture("touch 233 270 233 190")
        self.assertEqual(self.image()[2], 64 - 80)
        moved = await self.dial.panel()

        # Compare the overlapping RGB565 rows, away from the header and scrollbar.
        def band(frame, y):
            start = (y * 466 + 40) * 2
            return frame[start : start + 380 * 2]

        for y in range(110, 386):
            self.assertTrue(band(moved, y) == band(initial, y + 80), f"Artwork shifted at row {y}")

        # Travel far enough to replace the whole view, then retrace it.
        for _ in range(2):
            await self.gesture("turn 6")
        self.assertEqual(self.image()[2], 64 - 80 - 12 * 48)
        for _ in range(2):
            await self.gesture("turn -6")
        self.assertTrue(moved == await self.dial.panel())
        await self.gesture("touch 233 190 233 270", physical=True)
        self.assertTrue(initial == await self.dial.panel())
        self.tv.press.assert_not_awaited()
        self.assertEqual(self.calls, [])

    async def test_dial_press_pan_and_return(self):
        await self.gesture("touch 307 75 307 75", physical=True)
        self.assertEqual(self.dial.page, "handsets")
        await self.gesture("touch 336 130 336 130", physical=True)
        self.assertEqual(self.image()[5], "tv")
        self.assertEqual(self.image()[1:4], [8, 64, 450])
        min_left, max_left, _, _, step = self.image()[8]
        self.assertEqual((min_left, max_left), (8, 8))
        before = self.dial.current["version"]
        # The visible keys fit horizontally. Dragging cannot move them sideways.
        await self.gesture("touch 290 205 175 205")
        self.assertEqual(self.image()[1], min_left)
        # Scroll over the power key. Neither a turn nor a drag sends a key.
        await self.gesture("turn 2", physical=True)
        self.assertEqual(self.image()[2], 64 - 2 * step)
        await self.gesture("touch 84 279 84 87", physical=True)
        self.assertEqual(self.image()[2], -224)
        self.tv.press.assert_not_awaited()
        self.assertEqual(self.calls, [])
        stale = await self.room.input({"version": before, "gesture": "touch 109 178 109 178"}, False)
        self.assertEqual(stale.status, 409)
        # The LG Home polygon is now centered at (109, 178).
        sent = await self.gesture("touch 109 178 109 178", physical=True)
        self.assertEqual(sent["message"], "API sent")
        self.tv.press.assert_awaited_once_with("home")
        self.assertTrue(self.image()[6])
        await self.gesture("touch 329 77 329 77")
        self.assertEqual(self.image()[3], 675)
        self.assertEqual(self.image()[8][:2], [-169, -40])
        await self.gesture("touch 290 205 175 205")
        self.assertEqual(self.image()[1], -169)
        saved = self.image()[1:5]
        await self.gesture("touch 137 77 137 77", physical=True)
        self.assertEqual(self.dial.page, "home")
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 130 336 130")
        self.assertEqual(self.image()[1:5], saved)
        self.tv.press.assert_awaited_once_with("home")
        self.assertEqual(self.calls, [])

    async def test_delayed_ir_tap_after_another_view_returns_home(self):
        # The phone has the full remote open while the puck visits Settings.
        before = await self.displayed_version()
        await self.input({"page": "settings"})
        await self.input({"page": "home"})
        self.assertEqual(await self.tap("tv", "heart", version=before), 409)
        self.assertEqual(self.calls, [])
        self.assertEqual(await self.tap("tv", "heart"), "IR sent")
        self.assertEqual([body["command"] for _, body in self.calls], ["Custom"])

    async def test_choose_once_and_never_repeat_after_lost_reply(self):
        self.assertEqual(await self.tap("tv", "home", api_keys=[], key="power"), "API sent")
        self.tv.press.assert_awaited_once_with("home")
        self.tv.press.side_effect = TimeoutError
        self.assertEqual(await self.tap("tv", "home"), "API uncertain")
        self.assertEqual(self.calls, [])
        self.assertEqual(await self.tap("tv", "guide"), "IR sent")
        self.assertEqual(
            self.calls, [("remote", {"entity_id": "remote.room", "device": "LG", "command": "Guide"})]
        )
        self.devices.tv = None
        self.assertEqual(await self.tap("tv", "home"), "IR sent")
        self.assertEqual(self.calls[-1][1]["command"], "Home")
        self.assertEqual(await self.tap("tv", "up"), "No IR command")
        self.assertEqual(await self.tap("tv", "power"), "Key disabled")
        self.assertEqual(await self.tap("tv", "home", revision="stale"), 409)
        self.assertEqual(len(self.calls), 2)
        self.assertEqual(await self.tap("tv", "heart"), "IR sent")
        self.assertEqual(self.calls[-1][1]["command"], "Custom")

    async def test_pairing_starts_after_firmware_selects_ir(self):
        request = self.dial.board.request

        async def begin_pairing(event):
            response = await request(event)
            if response.get("handset_press"):
                self.assertEqual(response["action"]["key"], "infrared")
                self.devices.pairing.pending = object()
            return response

        with (
            patch.object(self.devices.pairing, "pending", None),
            patch.object(self.dial.board, "request", begin_pairing),
        ):
            self.assertEqual(await self.tap("tv", "guide"), "Remote changed")
        self.assertEqual(self.calls, [])
        self.tv.press.assert_not_awaited()

    async def test_panasonic_menus_and_lost_skip_reply(self):
        for profile, menus in (
            ("panasonic-n2qayb001206", {"top_menu": "Top", "popup_menu": "Popup"}),
            ("panasonic-n2qaya000217", {"disc_menu": "Combined"}),
        ):
            with self.subTest(profile=profile):
                previous = handsets.selection(self.dial.settings)
                commands = {"home": "Home", "back": "Return", **menus, "next": "Next chapter"}
                choice = {
                    "profile": profile,
                    "revision": 1,
                    "mode": "ir_only",
                    "ir": {"destination": "infrared.closet", "device": "disc", "commands": commands},
                }
                selected = {**previous, "remotes": {**previous["remotes"], "disc": choice}}
                saved = await self.room.remote_settings({"previous": previous, "selected": selected}, None)
                self.assertEqual(saved.status, 200, saved.text)
                self.revision = handsets.revision(self.dial)
                self.calls.clear()
                for key in commands:
                    expected = "IR uncertain" if key == "next" else "IR sent"
                    self.assertEqual(await self.tap("disc", key), expected)
                for key in ("eject", "power"):
                    self.assertEqual(await self.tap("disc", key), "Key disabled")
                self.assertEqual([body["command"] for _, body in self.calls], list(commands.values()))
                self.assertNotIn("disc", self.devices.readings())

    async def test_two_destinations_and_ip_only(self):
        # Original SVG coordinates cannot invoke hidden keys, even over direct Webmin input.
        for role in ("tv", "disc", "shield"):
            self.assertEqual(await self.tap(role, "netflix"), "No key")
        self.tv.press.assert_not_awaited()
        self.assertEqual(self.calls, [])
        self.assertEqual(await self.tap("disc", "play"), "IR sent")
        self.assertEqual(
            self.calls, [("puck_ir", {"entity_id": "infrared.closet", "device": "disc", "command": "play"})]
        )
        self.assertEqual(await self.tap("shield", "home"), "API unavailable")
        self.assertEqual(len(self.calls), 1)

    async def active_lg(self):
        client = WebOsClient("tv.invalid", "saved")
        self.enterContext(patch.object(client, "is_connected", return_value=True))
        client.tv_state.channels = []
        await client.set_power_state({"state": "Active"})
        await client.set_inputs_state([{"appId": "external.av", "id": "HDMI3", "label": "Receiver"}])
        await client.set_current_app_state("example.menu")
        self.devices.tv = Session(client)
        return client

    def reconnect_lg_on_press(self, client):
        exchange = self.dial.board.request

        async def reconnect(event):
            response = await exchange(event)
            if response.get("handset_press"):
                self.devices.tv = Session(client)
            return response

        return patch.object(self.dial.board, "request", reconnect)

    @staticmethod
    def lg_input_peer(client):
        async def switch(*_):
            await client.set_current_app_state("external.av")
            return {"returnValue": True}

        return patch.object(client, "request", side_effect=switch)

    async def test_lg_key_and_local_back_use_different_targets(self):
        client = await self.active_lg()
        send = AsyncMock()
        client.input_connection = SimpleNamespace(send_str=send)
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 130 336 130")
        for button in ("up", "select", "home_hub", "back"):
            self.assertEqual(await self.tap("tv", button), "API sent")
        self.assertEqual(self.dial.page, "handset")
        await self.gesture("touch 137 77 137 77", physical=True)
        self.assertEqual(self.dial.page, "home")
        self.assertEqual(
            send.await_args_list,
            [call(f"type:button\nname:{name}\n\n") for name in ("UP", "ENTER", "INPUT_HUB", "BACK")],
        )

        # A lost webOS write cannot trigger the old IR command. A session
        # replacement between hit test and dispatch cancels the next tap.
        send.side_effect = ConnectionError("closed")
        self.assertEqual(await self.tap("tv", "home"), "API uncertain")
        with self.reconnect_lg_on_press(client):
            self.assertEqual(await self.tap("tv", "home"), "Remote changed")
        self.assertEqual(send.await_count, 5)
        self.assertEqual(self.calls, [])

    async def test_lg_wheel_and_cc_use_the_displayed_app(self):
        client = await self.active_lg()
        send = AsyncMock()
        client.input_connection = SimpleNamespace(send_str=send)
        previous = handsets.selection(self.dial.settings)
        selected = deepcopy(previous)
        choice = selected["remotes"]["tv"]
        for button, key in (("heart", "tv_cc"), ("ai", "wheel_up"), ("guide", "wheel_down")):
            choice["overrides"][button] = {"action": {"action": "remote.key", "key": key}}
        saved = await self.room.remote_settings({"previous": previous, "selected": selected}, None)
        self.assertEqual(saved.status, 200, saved.text)
        self.revision = handsets.revision(self.dial)

        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 130 336 130")
        sent = await self.gesture("touch 233 403 233 403", physical=True)
        self.assertEqual(sent["message"], "API sent")
        self.assertIn("tv / ai -> wheel_up", sent["dial"]["output"][-1])
        await self.gesture("turn 1", physical=True)
        self.assertEqual(await self.tap("tv", "guide"), "API sent")
        self.assertEqual(await self.tap("tv", "heart"), "API sent")
        self.assertEqual(
            send.await_args_list,
            [
                call("type:scroll\ndx:0\ndy:-1\n\n"),
                call("type:scroll\ndx:0\ndy:1\n\n"),
                call("type:button\nname:CC\n\n"),
            ],
        )

        # The subscription changed while the P4 was checking the button. No refreshed sample yet.
        request = self.dial.board.request

        async def change_input(event):
            response = await request(event)
            if response.get("handset_press"):
                await client.set_current_app_state("external.av")
            return response

        with patch.object(self.dial.board, "request", change_input):
            self.assertEqual(await self.tap("tv", "heart"), "Remote changed")
        send.side_effect = ConnectionError("lost")
        self.assertEqual(await self.tap("tv", "ai"), "API uncertain")
        self.assertEqual(send.await_count, 4)
        self.devices.tv = None
        for button in ("ai", "guide", "heart"):
            self.assertEqual(await self.tap("tv", button), "Requires API")
        self.assertEqual(self.calls, [])
        self.assertEqual(self.peer.writes, [])

    async def test_lg_input_is_one_confirmed_port_change(self):
        client = await self.active_lg()
        menu = await self.room.remote_settings({}, None)
        self.assertEqual(json.loads(menu.body)["tv_inputs"], {"HDMI3": "Receiver"})

        with self.lg_input_peer(client) as request:
            await self.gesture("touch 307 75 307 75")
            await self.gesture("touch 336 130 336 130")
            # The AI button is reassigned in this room. The dial and Webmin share it.
            result = await self.gesture("touch 233 403 233 403", physical=True)
            self.assertEqual(result["message"], "API confirmed")
            self.assertEqual(self.devices.readings()["tv"]["input_id"], "HDMI3")
            self.assertEqual(await self.tap("tv", "ai", input="HDMI1"), "Already set")
            request.assert_awaited_once_with("tv/switchInput", {"inputId": "HDMI3"})

            await client.set_current_app_state("example.menu")
            request.side_effect = WebOsTvCommandError("reply lost")
            self.assertEqual(await self.tap("tv", "ai"), "API uncertain")
            await client.set_inputs_state([])
            self.assertEqual(await self.tap("tv", "ai"), "Requires API")
            self.assertEqual(request.await_count, 2)
        self.assertEqual(self.calls, [])
        self.assertEqual(self.peer.writes, [])

    async def test_lg_port_from_player_and_receiver_without_an_lg_handset(self):
        previous = handsets.selection(self.dial.settings)
        selected = deepcopy(previous)
        remotes = selected["remotes"]
        del remotes["tv"]
        disc = remotes["disc"]
        disc["mode"] = "ip_first"
        disc["ir"]["commands"]["tv_input"] = "Old input"
        port = {"action": {"action": "tv.input", "value": "HDMI3"}}
        disc["overrides"] = {"tv_input": port}
        remotes["receiver"]["overrides"] = {"movie": port}
        remotes["shield"]["overrides"] = {"menu": port}
        saved = await self.room.remote_settings({"previous": previous, "selected": selected}, None)
        self.assertEqual(saved.status, 200, saved.text)
        self.revision = handsets.revision(self.dial)

        client = await self.active_lg()
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 130 336 130 336")
        x, y = self.key_center("disc", "tv_input")
        left, top, width = self.image()[1:4]
        point = f"{round(left + x * width / 480)} {round(top + y * width / 480)}"

        with self.lg_input_peer(client) as request:
            pressed = await self.gesture(f"touch {point} {point}", physical=True)
            self.assertEqual(pressed["message"], "API confirmed")
            self.assertIn("disc / tv_input -> LG / HDMI3", pressed["dial"]["output"][-1])
            self.assertEqual(await self.tap("shield", "menu"), "Already set")
            request.assert_awaited_once_with("tv/switchInput", {"inputId": "HDMI3"})

            # Reconnecting the LG must invalidate a press on the Denon drawing.
            await client.set_current_app_state("example.menu")
            with self.reconnect_lg_on_press(client):
                self.assertEqual(await self.tap("receiver", "movie"), "Remote changed")
            request.side_effect = WebOsTvCommandError("reply lost")
            self.assertEqual(await self.tap("disc", "tv_input"), "API uncertain")
            await client.set_inputs_state([])
            self.assertEqual(await self.tap("disc", "tv_input"), "Requires API")
            self.assertEqual(request.await_count, 2)

        self.assertEqual(self.calls, [])
        self.assertEqual(self.peer.writes, [])
        self.assertEqual(await self.tap("disc", "play"), "IR sent")
        self.assertEqual([body["command"] for _, body in self.calls], ["play"])

    async def test_tv_rocker_uses_only_the_assigned_target(self):
        # The TV offers up, but this room assigned up to the offline Denon.
        self.tv.available_keys = ("volume_up",)
        self.assertEqual(await self.tap("tv", "volume_up"), "Requires API")
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        self.assertEqual(await self.tap("tv", "volume_up"), "Check volume limit")
        # Down still targets the TV. The receiver cannot supply a missing TV key.
        self.assertEqual(await self.tap("tv", "volume_down"), "Requires API")
        self.tv.press.assert_not_awaited()
        self.assertEqual(self.peer.writes, [])
        self.assertEqual(self.calls, [])

    async def assign_receiver(self, action, assignments):
        previous = handsets.selection(self.dial.settings)
        selected = deepcopy(previous)
        for role, button, value in assignments:
            overrides = selected["remotes"][role].setdefault("overrides", {})
            overrides[button] = {"action": {"action": action, "value": value}}
        saved = await self.room.remote_settings({"previous": previous, "selected": selected}, None)
        self.assertEqual(saved.status, 200, saved.text)
        self.revision = handsets.revision(self.dial)

    async def test_receiver_inputs_on_other_handsets(self):
        await self.assign_receiver(
            "receiver.input", [("tv", "heart", "BD"), ("shield", "menu", "SAT/CBL"), ("disc", "play", "BD")]
        )
        menu = json.loads((await self.room.buttons()).body)
        keys = {key["button"]: key["assignment"] for key in menu["devices"]["handsets"]["tv"]}
        self.assertEqual(keys["heart"], "Denon input BD")
        # Even a matching TV port and an old IR assignment cannot take this press.
        self.tv.inputs = {"BD": "Blu-ray"}
        self.assertEqual(await self.tap("tv", "heart"), "Requires API")
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        self.assertEqual(await self.tap("disc", "play"), "Requires API")  # IR only
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 130 336 130")
        self.peer.lost_reply = True
        pressed = await self.gesture("touch 357 168 357 168", physical=True)
        self.assertEqual(pressed["message"], "API uncertain")
        self.assertIn("tv / heart -> Denon / BD", pressed["dial"]["output"][-1])
        self.assertIsNone(self.dial.check_at)
        self.peer.lost_reply = False
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        self.assertEqual(await self.tap("tv", "heart", input="SAT/CBL"), "Already set")
        self.peer.source = "MPLAY"  # Changed since the displayed reading.
        self.assertEqual(await self.tap("shield", "menu"), "API unavailable")
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        self.assertEqual(await self.tap("shield", "menu"), "API sent")
        self.peer.power = "STANDBY"
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        self.assertEqual(await self.tap("tv", "heart"), "Requires API")
        self.assertEqual([path for path, _ in self.peer.writes], [DISC, CABLE])
        self.tv.press.assert_not_awaited()
        self.assertEqual(self.calls, [])

    async def assign_compression(self):
        await self.assign_receiver(
            "receiver.compression",
            [("tv", "heart", "medium"), ("receiver", "movie", "off"), ("shield", "menu", "auto")],
        )

    async def test_handsets_share_denon_compression_with_the_dial(self):
        await self.assign_compression()
        # The LG heart retains a learned IR name. It must never carry this action.
        self.assertEqual(await self.tap("tv", "heart"), "Requires API")
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 336 130 336 130")
        self.peer.lost_reply = True
        pressed = await self.gesture("touch 357 168 357 168", physical=True)
        self.assertEqual(pressed["message"], "API confirmed")
        self.assertIn("Reply lost", str(pressed["dial"]["output"]))
        self.assertIn("Medium confirmed", str(pressed["dial"]["output"]))
        self.assertIn("API confirmed", str(pressed["dial"]["commands"]))
        self.assertIsNone(self.dial.check_at)
        self.assertEqual(await self.tap("tv", "heart", value="high"), "Already set")
        self.peer.lost_reply = False
        self.assertEqual(await self.tap("receiver", "movie"), "API confirmed")
        self.assertIn("Off confirmed", str(self.dial.current["output"]))
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM, OFF])
        self.tv.press.assert_not_awaited()
        self.assertEqual(self.calls, [])

    async def test_compression_checks_the_soundtrack_before_writes_and_retries(self):
        await self.assign_compression()
        self.enterContext(patch.object(devices, "address", return_value=self.host))
        self.room.monitor.wifi = WIFI
        for codec, role, button, reason in (
            ("PCM", "receiver", "movie", "PCM"),
            ("DTS-HD MA", "shield", "menu", "No Auto"),
        ):
            self.peer.codec = codec
            self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
            self.assertEqual(await self.tap(role, button), "DRC / " + reason)
        self.assertEqual(self.peer.writes, [])
        # Fixed levels work on DTS. Switching input before a retry must cancel it.
        self.peer.stuck = True
        self.assertEqual(await self.tap("tv", "heart"), "API sent")
        self.peer.source = "BD"
        await asyncio.wait_for(self.room.retry_task, 10)
        self.assertIn("Source changed", str(self.dial.current["output"]))
        self.assertEqual([path for path, _ in self.peer.writes], [MEDIUM])
        self.assertEqual(self.calls, [])

    async def test_denon_case_gradient_on_panel(self):
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 130 130 130 130")
        view = {"scale": 1, "x": 0.5, "y": 650 / 2140}
        await self.dial.set_view("receiver", view, self.devices.readings())
        left, top, width = self.image()[1:4]
        panel = await self.dial.panel()

        # Sample the case below HEOS and Internet Radio. With only two SVG
        # stops, LVGL extended the bright edge across both points (green 77).
        def green(x):
            row = top + round(673 * width / 480)
            column = left + round(x * width / 480)
            offset = (row * 466 + column) * 2
            rgb565 = int.from_bytes(panel[offset : offset + 2], "little")
            return ((rgb565 >> 5) & 63) * 255 / 63

        self.assertAlmostEqual(green(104), 45, delta=6)
        self.assertAlmostEqual(green(370), 30, delta=6)

    async def test_denon_menu_keys_on_panel_and_in_webmin(self):
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        reads = self.peer.reads
        await self.gesture("touch 307 75 307 75")
        await self.gesture("touch 130 130 130 130")
        await self.dial.set_view(
            "receiver", {"scale": 1, "x": 0.5, "y": 1168 / 2140}, self.devices.readings()
        )
        self.assertEqual(self.peer.writes, [])
        # Tap Enter at the center of the installed RC-1262 D-pad on the P4.
        left, top, width = self.image()[1:4]
        point = f"{round(left + width / 2)} {round(top + 1168 * width / 480)}"
        sent = await self.gesture(f"touch {point} {point}", physical=True)
        self.assertEqual(sent["message"], "API sent")
        self.assertIn("receiver / select", sent["dial"]["output"][-1])
        for button in ("up", "right", "down", "left", "option", "info", "back"):
            self.assertEqual(await self.tap("receiver", button, key="power"), "API sent")
        self.assertEqual(self.dial.page, "handset")
        # Setup is a toggle on the original. Neither that nor page up is an arrow.
        for button in ("setup", "page_up"):
            self.assertEqual(await self.tap("receiver", button), "API unavailable")
        await self.gesture("touch 137 77 137 77", physical=True)
        self.assertEqual(self.dial.page, "home")
        codes = ("ENT", "CUP", "CRT", "CDN", "CLT", "OPT", "INF", "RTN")
        self.assertEqual(self.peer.writes, [(MENU + code, reads) for code in codes])
        self.assertEqual(self.peer.reads, reads)
        self.assertEqual(self.calls, [])
        self.tv.press.assert_not_awaited()

    async def test_denon_setup_and_no_menu_replay(self):
        previous = handsets.selection(self.dial.settings)
        selected = deepcopy(previous)
        selected["remotes"]["receiver"].update(
            mode="ip_first",
            ir={
                "destination": "remote.room",
                "device": "AVR",
                "commands": {"up": "Cursor up", "select": "Enter", "setup": "Setup"},
            },
            overrides={
                "page_up": {"action": {"action": "remote.key", "key": "setup_open"}},
                "page_down": {"action": {"action": "remote.key", "key": "setup_close"}},
            },
        )
        saved = await self.room.remote_settings({"previous": previous, "selected": selected}, None)
        self.assertEqual(saved.status, 200, saved.text)
        self.revision = handsets.revision(self.dial)
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        for button in ("page_up", "page_down"):
            self.assertEqual(await self.tap("receiver", button), "API sent")

        self.peer.lost_reply = True
        self.assertEqual(await self.tap("receiver", "select"), "API uncertain")
        self.assertIsNone(self.dial.check_at)
        self.peer.lost_reply = False
        self.peer.source = "BD"  # Changed after the last displayed sample.
        self.assertEqual(await self.tap("receiver", "up"), "API unavailable")
        self.assertEqual(
            [path for path, _ in self.peer.writes], [MENU + "MEN%20ON", MENU + "MEN%20OFF", MENU + "ENT"]
        )
        self.assertEqual(self.calls, [])

        # Original Setup still uses its learned toggle. Only a fresh offline press uses the backup.
        self.assertEqual(await self.tap("receiver", "setup"), "IR sent")
        self.devices.last.pop("denon")
        self.assertEqual(await self.tap("receiver", "up"), "IR sent")
        self.assertEqual([body["command"] for _, body in self.calls], ["Setup", "Cursor up"])

    async def test_receiver_limit_and_direct_input(self):
        self.devices.last["denon"] = Sample(await controls.receiver(self.host, self.peer.model))
        self.assertEqual(await self.tap("receiver", "volume_up"), "Check volume limit")
        self.assertEqual(self.peer.writes, [])
        self.assertEqual(await self.tap("receiver", "bluray"), "API sent")
        self.assertEqual([path for path, _ in self.peer.writes], [DISC])
        self.assertEqual(self.calls, [])
