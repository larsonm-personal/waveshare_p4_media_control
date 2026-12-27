"""Accessory buttons on ESP-EMU with a private, loopback Home Assistant peer."""

import asyncio
import json
import time
import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from ha_peer import LAMP, PLUG, SCENE, SUBS, TOKEN, HaPeer
from room_fixture import WIFI, RoomTest

from desktop.room_pc import addresses, app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.errors import Problem, SettingsError
from desktop.room_pc.storage.profile import Profile
from desktop.room_pc.storage.usb_files import UsbFiles


@unittest.skipUnless(IMAGE.exists(), "Build the live ESP32-P4 firmware first")
class HomeAssistantTest(RoomTest):
    async def prepare(self, *, lighting=False):
        self.peer = HaPeer()
        self.origin = await self.peer.serve(self)
        self.enterContext(patch.object(addresses, "address", return_value="127.0.0.1"))
        UsbFiles(self.profile)
        path = self.profile.usb / "room.jsonc"
        room = json.loads(
            "\n".join(line for line in path.read_text().splitlines() if not line.startswith("//"))
        )
        if lighting:
            room["lighting_scenes"] = {"movie_lights": {"label": "Movie lights"}}
            self.peer.states.update({SCENE: "unknown", "scene.away": "unavailable"})
        else:
            room["switches"]["lamp"] = {"label": "Reading lamp", "via": "home_assistant"}
        room["volume_ceiling_db"] = -40
        room["scene_worker"] = {"max_attempts": 2, "timeout_ms": 2200}
        path.write_text(json.dumps(room))
        self.room = app.Room(self.profile)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.room.wifi = AsyncMock(return_value=WIFI)
        self.room.start_live = AsyncMock()
        self.dial = self.room.dial

    async def api(self, action, **form):
        form["attempt"] = "accessories"
        request = SimpleNamespace(
            match_info={"action": action}, method="POST", secure=False, json=AsyncMock(return_value=form)
        )
        response = await self.room.api(request)
        self.assertEqual(response.status, 200, response.text)
        return json.loads(response.body)

    def public(self, data):
        self.assertNotRegex(json.dumps(data), r"private_|private-accessory|127\.0\.0\.1|Bearer ")

    async def shortcut_without_button(self):
        menu = json.loads((await self.room.buttons()).body)
        pages = menu["pages"]
        pages["shortcuts"] = [{"mods": ["ctrl"], "key": "l", "bind": pages["home"]["right"]}]
        pages["home"]["right"] = "next"
        draft = {"revision": menu["revision"], "action": "apply", "draft": json.dumps(pages)}
        result = await self.room.buttons(draft)
        self.assertEqual(result.status, 200, result.text)
        self.assertEqual(self.peer.writes(), [])
        frame = await self.dial.frame(self.room.devices.readings())
        self.room.wifi_checked = time.monotonic()
        result = await self.room.input(
            {"version": frame["version"], "usage": 15, "modifier": "ctrl", "shift": False}, False
        )
        self.assertEqual(result.status, 200, result.text)

    async def tap(self, x=411, physical=False):
        frame = await self.dial.frame(self.room.devices.readings())
        self.room.wifi_checked = time.monotonic()
        result = await self.room.input(
            {"version": frame["version"], "gesture": f"touch {x} 233 {x} 233"}, physical
        )
        self.assertEqual(result.status, 200, result.text)
        self.public(self.dial.current)
        self.public(self.room.state(False))

    def log(self):
        return "\n".join(self.dial.current["output"])


class OutletReviewTests(HomeAssistantTest):
    async def test_check_dual_outlet_channels_before_saving_and_after_restart(self):
        await self.prepare()
        left = "switch.private_left_channel_2"
        right = "switch.private_right_channel_1"
        self.peer.states = {
            "switch.private_left_channel_1": "on",
            left: "off",
            right: "on",
            "switch.private_right_channel_2": "off",
        }
        chosen = {"sub_a": left, "sub_b": right}
        form = {"origin": self.origin, "switches": {**chosen, "lamp": ""}}
        before = self.profile.file.read_bytes()
        account = self.profile.usb / "home_assistant.jsonc"
        original = account.read_bytes()
        found = await self.api("switches", origin=self.origin, token=TOKEN, allow_http=True)
        self.assertEqual(set(found["choices"]), set(self.peer.states))
        deadline = self.room.pairings.pending["home_assistant"].timer
        self.peer.requests.clear()

        # A changed peer must be visible before Save, without feeding draft
        # channels to the running dial or extending the token's lifetime.
        self.peer.states[left] = "on"
        self.peer.states[right] = "off"
        result = await self.api("check-links", **form)
        self.assertEqual(result, {"states": {"sub_a": "on", "sub_b": "off"}})
        self.assertCountEqual(self.peer.requests, ["/api/states/" + name for name in chosen.values()])
        self.assertIs(self.room.pairings.pending["home_assistant"].timer, deadline)
        self.assertNotIn("home_assistant", self.room.devices.readings())
        self.peer.states[left] = "unavailable"
        self.assertEqual((await self.api("check-links", **form))["states"]["sub_a"], "unavailable")
        with self.assertRaisesRegex(Problem, "unavailable"):
            await self.api("assign", **form)
        self.assertEqual(account.read_bytes(), original)
        self.assertEqual(self.profile.file.read_bytes(), before)

        self.peer.states[left] = "on"
        await self.api("assign", **form)
        self.assertFalse(self.peer.writes())
        self.assertFalse(self.room.pairings.pending)
        self.assertIn(self.origin, account.read_text())
        for channel in chosen.values():
            self.assertIn(channel, account.read_text())
        for path in self.profile.usb.rglob("*"):
            if path.is_file():
                self.assertNotIn(TOKEN.encode(), path.read_bytes(), path.name)
        self.public(self.log())
        await self.room.close_watch(None)

        self.peer.requests.clear()
        self.peer.states[left] = "off"
        self.peer.states[right] = "on"
        reopened = app.Room(Profile(self.path))
        self.addAsyncCleanup(reopened.close_watch, None)
        self.assertEqual(reopened.devices.assignments(self.origin), chosen)
        await reopened.devices.refresh("home_assistant", WIFI)
        state = json.loads((await reopened.live_state(False)).body)
        self.assertCountEqual(self.peer.requests, ["/api/states/" + name for name in chosen.values()])
        outlets = state["readings"]["home_assistant"]
        self.assertEqual(
            {role: row["state"] for role, row in outlets.items()}, {"sub_a": "off", "sub_b": "on"}
        )
        self.assertEqual(state["dial"]["page"], "home")
        self.public(state)


class AccessoryTests(HomeAssistantTest):
    async def asyncSetUp(self):
        await self.prepare()
        await self.assign(LAMP)
        menu = json.loads((await self.room.buttons()).body)
        self.public(menu)
        self.assertEqual(
            menu["devices"]["home_assistant"]["switch"]["targets"],
            [{"id": "lamp", "label": "Reading lamp", "state": "Off"}],
        )
        self.pages = menu["pages"]
        for slot, value in (("right", "on"), ("left", "off")):
            self.pages["home"][slot] = {
                "device": "home_assistant",
                "action": "switch",
                "target": "lamp",
                "value": value,
            }
        draft = {"revision": menu["revision"], "action": "preview", "draft": json.dumps(self.pages)}
        preview = await self.room.buttons(draft)
        self.assertEqual(preview.status, 200, preview.text)
        self.public(preview.text)
        draft["action"] = "apply"
        self.assertEqual((await self.room.buttons(draft)).status, 200)
        self.assertEqual(self.peer.writes(), [])
        self.peer.requests.clear()

    async def assign(self, lamp):
        saved = self.profile.data.get("home_assistant")
        menu = await self.api("switches", origin=self.origin, token="" if saved else TOKEN, allow_http=True)
        self.assertEqual(menu["accessories"], ["lamp"])
        if saved:
            for role, name in SUBS.items():
                self.assertEqual(menu["assigned"][role], name)
        await self.api("assign", origin=self.origin, switches={**SUBS, "lamp": lamp})
        self.room.monitor.wifi = WIFI

    async def test_lamp_shortcut(self):
        await self.shortcut_without_button()
        self.assertIn("HA lamp on confirmed", self.log())
        self.assertEqual(self.peer.writes(), [("/api/services/light/turn_on", {"entity_id": LAMP})])

    async def test_light_lost_reply_recheck_and_unavailable(self):
        self.peer.lost_reply = True
        await self.tap(physical=True)
        self.assertIn("Reply lost", self.log())
        self.assertIn("HA lamp on confirmed", self.log())
        self.assertIsNone(self.dial.check_at)
        get = "/api/states/" + LAMP
        self.assertEqual(self.peer.requests, [get, ("/api/services/light/turn_on", {"entity_id": LAMP}), get])
        await self.tap()
        self.assertIn("already set", self.log())
        self.peer.lost_reply = False
        await self.tap(55)
        self.assertIn("HA lamp off confirmed", self.log())
        self.peer.states[LAMP] = "unavailable"
        await self.tap()
        self.assertIn("Unavailable", self.log())
        self.assertEqual(self.peer.requests[-1], get)
        self.assertEqual(
            self.peer.writes(),
            [
                ("/api/services/light/turn_on", {"entity_id": LAMP}),
                ("/api/services/light/turn_off", {"entity_id": LAMP}),
            ],
        )
        count = len(self.peer.requests)
        await self.tap()
        self.assertEqual(len(self.peer.requests), count)

    async def test_wifi_loss_during_write_does_not_start_a_followup_read(self):
        self.peer.release.clear()
        tap = asyncio.create_task(self.tap())
        try:
            await asyncio.wait_for(self.peer.received.wait(), 10)
            await self.room.monitor.check(None)
        finally:
            self.peer.release.set()
            await tap
        # The switch accepted the request, but the previous link cannot
        # supply confirmation or start another authenticated request.
        self.assertEqual(len(self.peer.writes()), 1)
        self.assertEqual(self.peer.requests[-1], self.peer.writes()[0])
        self.assertNotIn("home_assistant", self.room.devices.last)
        self.assertIsNone(self.dial.check_at)

    async def test_accepted_switch_needs_fresh_feedback_before_retry(self):
        self.peer.stuck = True
        await self.tap()
        self.assertNotIn("confirmed", self.log())
        self.assertEqual(len(self.peer.writes()), 1)
        self.peer.states[LAMP] = "on"  # The relay catches up after the first GET.
        await asyncio.wait_for(self.room.retry_task, 6)
        self.assertIn("HA lamp on confirmed", self.log())
        self.assertEqual(len(self.peer.writes()), 1)
        self.assertEqual(self.peer.requests[-2:], ["/api/states/" + LAMP] * 2)

    async def test_relink_keeps_unavailable_outlet_and_public_binding(self):
        old = await self.dial.frame(self.room.devices.readings())
        del self.peer.states[SUBS["sub_a"]]
        await self.assign("")
        await self.tap()
        self.assertFalse(self.peer.writes())
        await self.assign(PLUG)
        stale = await self.room.input({"version": old["version"], "gesture": "touch 411 233 411 233"}, False)
        self.assertEqual(stale.status, 409)
        await self.tap()
        self.assertEqual(self.peer.writes(), [("/api/services/switch/turn_on", {"entity_id": PLUG})])
        folder = self.profile.usb
        self.public((folder / "pages/home.jsonc").read_text())
        self.assertNotIn(TOKEN, (folder / "home_assistant.jsonc").read_text())
        reboot = UsbFiles(Profile(self.path))
        self.assertEqual(reboot.settings["pages"], self.pages)
        expected = {role: {"entity_id": name} for role, name in {**SUBS, "lamp": PLUG}.items()}
        self.assertEqual(reboot.account["switches"], expected)
        # Reassign the same button through a USB edit.
        expected["lamp"]["entity_id"] = LAMP
        (folder / "home_assistant.jsonc").write_text(
            json.dumps({"origin": self.origin, "switches": expected})
        )
        self.assertEqual(UsbFiles(Profile(self.path)).account["switches"], expected)

    async def test_guard_and_alias_rejected_before_dispatch(self):
        menu = json.loads((await self.room.buttons()).body)
        for bad in ("sub_a", "missing", LAMP):
            self.pages["home"]["right"]["target"] = bad
            result = await self.room.buttons(
                {"action": "apply", "revision": menu["revision"], "draft": json.dumps(self.pages)}
            )
            self.assertEqual(result.status, 422)
        with self.assertRaises(Problem):
            await self.assign(SUBS["sub_b"])
        saved = self.profile.data["home_assistant"]
        for role, name in (("lamp", SUBS["sub_b"]), ("sub_a", LAMP)):
            links = {**saved["switches"], role: {"entity_id": name}}
            with self.assertRaises(SettingsError):
                self.dial.drive.write("home_assistant", dict(saved, switches=links))
        self.assertFalse(self.peer.writes())

    async def test_retry_budget_and_link_change(self):
        self.peer.stuck = True
        await self.tap()
        # The test has no Wi-Fi monitor. Supply the same periodic presence check.
        async with asyncio.timeout(10):
            while not self.room.retry_task.done():
                self.room.wifi_checked = time.monotonic()
                await asyncio.wait([self.room.retry_task], timeout=1)
            await self.room.retry_task
        self.assertEqual(len(self.peer.writes()), 2)
        self.assertIn("Retry 1/1", self.log())
        self.assertIn("Timed out", self.log())
        await self.tap()
        await self.assign(PLUG)
        await asyncio.wait_for(self.room.retry_task, 5)
        self.assertEqual(len(self.peer.writes()), 3)
        self.assertEqual(self.peer.states[PLUG], "off")


class LightingTests(HomeAssistantTest):
    async def asyncSetUp(self):
        await self.prepare(lighting=True)
        menu = await self.api("switches", origin=self.origin, token=TOKEN, allow_http=True)
        self.assertEqual(menu["choices"][SCENE]["state"], "ready")
        self.assertEqual(menu["lighting"], {"movie_lights": "Movie lights"})
        self.assertEqual(menu["accessories"], [])
        self.assertEqual(menu["assigned"], {})
        self.scene = {"movie_lights": SCENE}

    async def link(self):
        await self.api("assign", origin=self.origin, switches=SUBS, lighting_scenes=self.scene)
        self.room.monitor.wifi = WIFI
        menu = json.loads((await self.room.buttons()).body)
        self.public(menu)
        options = menu["devices"]["home_assistant"]
        self.assertNotIn("switch", options)
        self.assertEqual(
            options["activate_scene"]["targets"],
            [{"id": "movie_lights", "label": "Movie lights", "linked": True}],
        )
        pages = menu["pages"]
        pages["home"]["right"] = {
            "device": "home_assistant",
            "action": "activate_scene",
            "target": "movie_lights",
            "label": "Lights",
        }
        draft = {"revision": menu["revision"], "draft": json.dumps(pages)}
        for action in ("preview", "apply"):
            response = await self.room.buttons(dict(draft, action=action))
            self.assertEqual(response.status, 200, response.text)
            self.public(response.text)
        self.assertEqual(self.peer.writes(), [])
        self.peer.requests.clear()

    async def test_movie_favorites_from_live_files(self):
        await self.api("assign", origin=self.origin, switches=SUBS, lighting_scenes=self.scene)
        await self.dial.board.close()
        self.peer.requests.clear()
        folder = self.profile.usb / "pages"
        pages = self.dial.settings["pages"]
        launch = {"action": "page.open", "page": "favorites"}
        pages["home"]["right"] = launch
        pages["shortcuts"] = [{"mods": ["ctrl"], "key": "f", "bind": launch}]
        panel = pages["favorites"]
        panel["captions"]["title"] = "Movie controls"
        panel["top"] = {"device": "denon", "action": "compression", "choose": True, "label": "Sound"}
        panel["right"] = {"action": "handset.press", "role": "tv", "button": "home"}
        panel["bottom"] = {
            "device": "home_assistant",
            "action": "activate_scene",
            "target": "movie_lights",
            "label": "Lights",
        }
        for name in ("home", "favorites", "shortcuts"):
            (folder / f"{name}.jsonc").write_text(
                "// Movie controls\n" + json.dumps(pages[name]), encoding="ascii"
            )

        room = app.Room(Profile(self.path))
        self.addAsyncCleanup(room.close_watch, None)
        dial = room.dial

        async def send(*, physical=False, **event):
            frame = await dial.frame(room.devices.readings())
            room.wifi_checked = time.monotonic()
            response = await room.input({"version": frame["version"], **event}, physical)
            self.assertEqual(response.status, 200, response.text)
            return json.loads(response.body)["dial"]

        with patch.object(room, "dispatch", side_effect=AssertionError("Unexpected equipment request")):
            menu = json.loads((await room.buttons()).body)
            self.assertEqual(menu["pages"]["favorites"], panel)
            draft = {"revision": menu["revision"], "draft": json.dumps(menu["pages"])}
            preview = await room.buttons({**draft, "action": "preview"})
            self.assertEqual(preview.status, 200, preview.text)
            expected = json.loads(preview.body)["Favorites"][0]
            for label in ("Movie controls", "Sound", "Lights", "Back"):
                self.assertIn(label, str(expected))
            result = await room.buttons({**draft, "action": "apply"})
            self.assertEqual(result.status, 200, result.text)
            opened = await send(gesture="touch 411 233 411 233", physical=True)
            self.assertEqual(dial.page, "favorites")
            self.assertEqual(opened["commands"], expected)
            await send(gesture="touch 233 411 233 411")
            self.assertIsNone(room.lighting_task)
            await send(gesture="touch 233 233 233 233")
            self.assertEqual(dial.page, "home")
            await send(page="settings")
            await send(usage=9, modifier="ctrl", shift=False)
            self.assertEqual(dial.page, "favorites")
            await send(usage=0x29)
            self.assertEqual(dial.page, "settings")
        self.assertEqual(self.peer.requests, [])

        room.monitor.wifi = WIFI
        await room.devices.refresh("home_assistant", WIFI)
        await send(usage=9, modifier="ctrl", shift=False)
        self.assertEqual(dial.page, "favorites")
        await send(gesture="touch 233 411 233 411")
        self.assertIsNotNone(room.lighting_task)
        await room.lighting_task
        self.assertEqual(self.peer.writes(), [("/api/services/scene/turn_on", {"entity_id": SCENE})])

    async def test_lighting_shortcut(self):
        await self.link()
        await self.shortcut_without_button()
        await self.room.lighting_task
        self.assertIn("movie_lights accepted", self.log())
        self.assertEqual(self.peer.writes(), [("/api/services/scene/turn_on", {"entity_id": SCENE})])

    async def test_selection_persists_without_crossing_domains(self):
        for entity in (LAMP, "scene.away", "scene.unknown"):
            with self.assertRaises(Problem):
                await self.api(
                    "assign", origin=self.origin, switches=SUBS, lighting_scenes={"movie_lights": entity}
                )
        with self.assertRaises(Problem):
            await self.api(
                "assign", origin=self.origin, switches=dict(SUBS, sub_a=SCENE), lighting_scenes=self.scene
            )
        await self.link()
        account = UsbFiles(Profile(self.path)).account
        self.assertEqual(account["lighting_scenes"], {"movie_lights": {"entity_id": SCENE}})
        self.assertEqual(set(account["switches"]), set(SUBS))
        self.public((self.profile.usb / "pages/home.jsonc").read_text())
        self.assertNotIn(TOKEN, (self.profile.usb / "home_assistant.jsonc").read_text())
        account["lighting_scenes"]["movie_lights"]["entity_id"] = LAMP
        (self.profile.usb / "home_assistant.jsonc").write_text(json.dumps(account))
        with self.assertRaises(SettingsError):
            UsbFiles(Profile(self.path))
        self.assertEqual(self.peer.requests, [])

    async def test_one_shot_while_volume_remains_available(self):
        await self.link()
        devices = self.room.devices
        self.profile.set("denon", {"host": "192.168.1.4", "model": "test"})
        denon = {"on": True, "db": -50.0, "muted": False, "input": "Game"}
        devices.last["denon"] = Sample(denon)

        def receive_volume(_host, _model, command):
            # Prove the turn reached the receiver while the lights were pending.
            # Release the HTTP reply before the emulator renders the new level.
            self.assertFalse(self.room.lighting_task.done())
            self.assertEqual((command["key"], command["db"]), ("volume", -50.5))
            self.peer.release.set()
            return {"level_result": "sent", "zone": {**denon, "db": -50.5}}

        self.peer.release.clear()
        try:
            await self.tap(physical=True)
            await asyncio.wait_for(self.peer.received.wait(), 2)
            self.assertFalse(devices.locks["home_assistant"].locked())
            await self.tap()
            with patch.object(app.controls, "receiver", side_effect=receive_volume) as receiver:
                result = await self.room.input(
                    {"version": self.dial.current["version"], "gesture": "turn -1"}, False
                )
                self.assertEqual(result.status, 200, result.text)
                receiver.assert_awaited_once()
        finally:
            self.peer.release.set()
        await self.room.lighting_task
        self.assertIn("movie_lights accepted", self.log())
        self.assertEqual(set(devices.observed()["outlets"]), set(SUBS))
        self.peer.lost_reply = True
        await self.tap()
        await self.room.lighting_task
        self.assertIn("movie_lights uncertain. No retry", self.log())
        self.assertIsNone(self.dial.check_at)
        self.peer.refuse = True
        await self.tap()
        await self.room.lighting_task
        self.assertIn("movie_lights refused", self.log())
        devices.last["home_assistant"] = Sample({"error": "Offline"})
        await self.tap()
        self.assertEqual(self.peer.requests, [("/api/services/scene/turn_on", {"entity_id": SCENE})] * 3)
