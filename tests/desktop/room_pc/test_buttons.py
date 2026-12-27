"""Webmin drafts on the live firmware with temporary settings and no network peers."""

import json
import shutil
import unittest
from unittest.mock import AsyncMock

from room_fixture import RoomTest

from desktop.room_pc import app
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.emulator.wheel import input_event
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.paths import ROOT
from desktop.room_pc.storage.profile import Profile


@unittest.skipUnless(IMAGE.exists(), "Build the live ESP32-P4 firmware first")
class ButtonTests(RoomTest):
    def open_room(self):
        room = app.Room(Profile(self.path))
        self.addAsyncCleanup(room.dial.board.close)
        room.start_live = AsyncMock()
        room.dispatch = AsyncMock()
        return room

    async def test_draft_save_reboot_and_external_edit(self):
        receiver = {"host": "192.0.2.42", "model": "AVR"}
        self.profile.set("denon", receiver)
        self.profile.set("shield", {"host": "192.0.2.43", "key": "private"})
        room = self.open_room()
        path = room.profile.usb / "pages/home.jsonc"
        original = path.read_bytes()
        before = await room.dial.frame({})
        pixels = await room.dial.panel()
        opened = await room.buttons()
        self.assertNotIn("192.0.2.", opened.text)
        self.assertNotIn("private", opened.text)
        menu = json.loads(opened.body)
        self.assertEqual(menu["devices"]["player"]["name"], "Player / Shield")
        compression = menu["devices"]["denon"]["compression"]
        self.assertIn("receiver", compression["blocked"]["medium"])
        self.assertNotIn("current", compression)
        pages = menu["pages"]
        pages["settings"]["sections"] = ["pairing.open", "shortcuts.open", "display.rows"]
        next(m for m in pages["menus"] if m["source"] == "shortcuts")["row"] = "none"
        button = {"device": "denon", "action": "compression", "value": "medium", "label": "Quiet"}
        self.assertIn({k: v for k, v in button.items() if k != "label"}, menu["choices"]["home"]["right"])
        pages["home"]["right"] = button
        pages["shortcuts"] = [{"mods": ["ctrl"], "key": "1", "bind": dict(button)}]
        draft = {"revision": menu["revision"], "action": "preview", "draft": json.dumps(pages)}
        preview = await room.buttons(draft)
        self.assertEqual(preview.status, 200, preview.text)
        self.assertIn("Quiet", preview.text)
        self.assertEqual(path.read_bytes(), original)
        self.assertEqual(await room.dial.panel(), pixels)
        self.assertEqual(await room.dial.frame({}), before)
        # Cancelling has no server-side state. Reopen, then move and save it.
        self.assertEqual(json.loads((await room.buttons()).body)["pages"], menu["defaults"])
        home = pages["home"]
        home["left"], home["right"] = home["right"], home["left"]
        draft["draft"] = json.dumps(pages)
        layout = json.loads((await room.buttons(draft)).body)
        draft["action"] = "apply"
        self.assertEqual((await room.buttons(draft)).status, 200)
        self.assertEqual((await room.buttons(draft)).status, 409)
        self.assertIn('"label": "Quiet"', path.read_text())
        self.assertEqual((await room.dial.frame({}))["commands"], layout["Home"][0])
        self.assertNotEqual(await room.dial.panel(), pixels)
        room.dispatch.assert_not_called()
        await room.dial.board.close()

        room = self.open_room()
        menu = json.loads((await room.buttons()).body)
        self.assertEqual(menu["pages"], pages)
        self.assertEqual((await room.dial.frame({}))["commands"], layout["Home"][0])
        pages["home"]["left"]["label"] = "Evening"
        path.write_text("// File edit\n" + json.dumps(pages["home"]))
        draft.update(revision=menu["revision"], draft=json.dumps(menu["defaults"]))
        with self.assertRaisesRegex(app.SettingsError, "changed on disk"):
            await room.buttons(draft)
        await room.reload_settings()
        self.assertEqual((await room.buttons(draft)).status, 409)
        menu = json.loads((await room.buttons()).body)
        self.assertEqual(menu["pages"], pages)
        draft["revision"] = menu["revision"]
        self.assertEqual((await room.buttons(draft)).status, 200)
        self.assertEqual(path.read_bytes(), original)
        self.assertEqual(Profile(self.path).data["denon"], receiver)
        self.assertEqual(Profile(self.path).data["shield"]["key"], "private")
        room.dispatch.assert_not_called()

    async def test_home_region_preview_and_taps_after_reboot(self):
        room = self.open_room()
        menu = json.loads((await room.buttons()).body)
        pages = menu["pages"]
        bottom = pages["home"]["regions"]["bottom"]
        draft = {"revision": menu["revision"], "action": "apply"}
        bottom["angle"] = [120, 205]  # Overlaps Next.
        rejected = await room.buttons({**draft, "draft": json.dumps(pages)})
        self.assertEqual(rejected.status, 422)

        bottom.update(radius=[150, 204], angle=[145, 205])
        draft["draft"] = json.dumps(pages)
        preview = await room.buttons({**draft, "action": "preview"})
        self.assertEqual(preview.status, 200, preview.text)
        commands = json.loads(preview.body)["Home"][0]
        self.assertTrue(any(c[0] == "arc" and c[3:7] == [204, 51, 56, 114] for c in commands))
        self.assertEqual(json.loads((await room.buttons()).body)["pages"], menu["defaults"])
        self.assertEqual((await room.buttons(draft)).status, 200)
        await room.dial.board.close()

        room = self.open_room()
        self.assertEqual(json.loads((await room.buttons()).body)["pages"], pages)
        self.assertEqual((await room.dial.frame({}))["commands"], commands)

        async def tap(x, y):
            frame = await room.dial.frame({})
            event = {"version": frame["version"], "gesture": f"touch {x} {y} {x} {y}"}
            self.assertEqual((await room.input(event, False)).status, 200)
            return room.dial.page

        self.assertEqual(await tap(233, 375), "home")  # Inner gap.
        self.assertEqual(await tap(135, 375), "home")  # Angular gap near Previous.
        self.assertEqual(await tap(233, 411), "scenes")
        room.dispatch.assert_not_called()

    async def test_readout_and_menu_files_on_reboot(self):
        room = self.open_room()
        readings = {"denon": {"on": True, "input": "MPLAY"}}
        original = await room.dial.frame(readings)
        panel = await room.dial.panel()
        pages = json.loads((await room.buttons()).body)["pages"]
        folder = room.profile.usb / "pages"
        await room.dial.board.close()

        pages["home"]["readouts"]["source"] = [17, -94, 162]
        pages["settings"]["sections"] = ["pairing.open", "display.rows"]
        pages["settings"]["captions"]["pairing"] = "Connect"
        pages["settings"]["list"].update(height=54, width=320, y=-8)
        pairing = next(m for m in pages["menus"] if m["source"] == "pairing")
        pairing["list"].update(exit={"center": [-48, 148], "size": [144, 44]}, exit_label="Leave")
        for stem, page in (
            ("home", pages["home"]),
            ("settings", pages["settings"]),
            ("menu_pairing", pairing),
        ):
            (folder / f"{stem}.jsonc").write_text(json.dumps(page), encoding="ascii")

        room = self.open_room()
        edited = await room.dial.frame(readings)
        self.assertTrue(any(c[:4] == ["text", 233, 129, 148] for c in original["commands"]))
        self.assertTrue(any(c[:4] == ["text", 250, 139, 162] for c in edited["commands"]))
        self.assertNotEqual(panel, await room.dial.panel())

        async def tap(x, y):
            event = input_event({"gesture": f"touch {x} {y} {x} {y}"}, True)
            await room.dial.apply(readings, event, room.dispatch)
            return room.dial.page

        self.assertEqual(await tap(233, 411), "scenes")
        self.assertEqual(await tap(233, 411), "settings")
        commands = room.dial.current["commands"]
        self.assertTrue(any(c[:5] == ["list", 73, 117, 320, 216] for c in commands))
        self.assertTrue(any(c[0] == "text" and c[2] == 144 and c[4] == "Connect" for c in commands))
        self.assertEqual(await tap(233, 144), "pairing")
        self.assertTrue(
            any(c[:3] == ["text", 185, 381] and "Leave" in c[4] for c in room.dial.current["commands"])
        )
        self.assertEqual(await tap(233, 411), "pairing")
        self.assertEqual(await tap(185, 381), "settings")
        await room.dial.board.close()

        shutil.copyfile(folder / "menu_pairing.template.jsonc", folder / "menu_pairing.jsonc")
        room = self.open_room()
        self.assertEqual((await room.dial.frame(readings))["commands"], edited["commands"])
        self.assertEqual(await tap(233, 411), "scenes")
        self.assertEqual(await tap(233, 411), "settings")
        self.assertEqual(await tap(233, 144), "pairing")
        self.assertEqual(await tap(185, 381), "pairing")
        self.assertEqual(await tap(233, 411), "settings")
        room.dispatch.assert_not_called()

    async def test_scene_geometry_survives_review_and_reboot(self):
        room = self.open_room()
        menu = json.loads((await room.buttons()).body)
        pages = menu["pages"]
        regions = pages["scenes"]["regions"]
        regions["top_left"] = {"radius": [88, 220], "angle": [255, 313]}
        regions["bottom_left"]["angle"] = [196, 250]
        regions["bottom"]["size"] = [160, 54]
        pages["scenes"]["retry"] = "none"
        for slot, scene in (("top_left", "disc"), ("top_right", "shield")):
            link = {"action": "scene.select", "scene": scene}
            self.assertIn(link, menu["choices"]["scenes"][slot])
            pages["scenes"][slot] = link
        draft = {"revision": menu["revision"], "draft": json.dumps(pages)}
        preview = await room.buttons({**draft, "action": "preview"})
        self.assertEqual(preview.status, 200, preview.text)
        commands = json.loads(preview.body)["Scenes"][0]
        self.assertTrue(any(c[0] == "arc" and c[3:7] == [220, 128, 166, 222] for c in commands))
        label = next(c for c in commands if c[0] == "text" and c[4] == "Blu-ray")
        self.assertLess(label[1], 100)
        self.assertEqual((await room.buttons({**draft, "action": "apply"})).status, 200)
        await room.dial.board.close()

        # Reorder only the scene definitions. The moved top left tile still owns Blu-ray.
        scenes = room.dial.settings["scenes"]
        scenes[0], scenes[1] = scenes[1], scenes[0]
        (room.profile.usb / "scenes.jsonc").write_text(json.dumps(scenes))
        room = self.open_room()
        saved = json.loads((await room.buttons()).body)
        self.assertEqual(saved["labels"][0]["id"], "shield")
        self.assertEqual(saved["pages"], pages)
        readings = {"denon": {"on": True, "input": "MPLAY"}}

        async def tap(x, y, physical=False):
            await room.dial.frame(readings)
            touch = {"gesture": f"touch {x} {y} {x} {y}"}
            await room.dial.apply(readings, input_event(touch, physical), room.dispatch)
            return room.dial.page

        self.assertEqual(await tap(233, 411), "scenes")
        self.assertIn(label, room.dial.current["commands"])
        self.assertEqual(await tap(130, 130), "scenes")  # Old tile location is now a gap.
        self.assertEqual(await tap(151, 234), "scenes")  # Short of the new inner edge.
        self.assertEqual(await tap(273, 411), "settings")  # Navigation above Phone.
        self.assertEqual(await tap(233, 411), "scenes")
        room.dispatch.assert_not_called()
        self.assertEqual(await tap(label[1], label[2], physical=True), "home")
        room.dispatch.assert_not_called()
        self.assertEqual(room.dial.scene["id"], "disc")
        self.assertEqual(room.dial.scene["state"], "pending")

    async def test_two_half_dial_tiles_survive_save_and_reboot(self):
        room = self.open_room()
        menu = json.loads((await room.buttons()).body)
        pages = menu["pages"]
        picker = pages["scenes"]
        picker["top_left"] = picker["top_right"] = "none"
        picker["regions"]["bottom_left"]["angle"] = [180, 0]
        picker["regions"]["bottom_right"]["angle"] = [0, 180]
        draft = {"revision": menu["revision"], "draft": json.dumps(pages)}
        preview = await room.buttons({**draft, "action": "preview"})
        self.assertEqual(preview.status, 200, preview.text)
        self.assertEqual((await room.buttons({**draft, "action": "apply"})).status, 200)
        await room.dial.board.close()

        room = self.open_room()
        saved = json.loads((await room.buttons()).body)
        self.assertEqual(saved["pages"]["scenes"], picker)
        # A restored upper tile would collide with its expanded neighbor.
        picker["top_left"] = "select scene 1"
        invalid = {"revision": saved["revision"], "action": "apply", "draft": json.dumps(pages)}
        self.assertEqual((await room.buttons(invalid)).status, 422)

        async def tap(x, y):
            frame = await room.dial.frame({})
            event = {"version": frame["version"], "gesture": f"touch {x} {y} {x} {y}"}
            self.assertEqual((await room.input(event, False)).status, 200)
            return room.dial.page

        self.assertEqual(await tap(233, 411), "scenes")
        self.assertEqual(await tap(233, 411), "settings")
        self.assertEqual(await tap(233, 411), "scenes")
        self.assertEqual(await tap(130, 130), "home")
        self.assertEqual(room.dial.scene["id"], menu["labels"][2]["id"])
        room.dispatch.assert_not_called()

    async def test_local_back_preserves_the_previous_page(self):
        room = self.open_room()
        menu = json.loads((await room.buttons()).body)
        pages = menu["pages"]
        pages["settings"]["bottom"] = {"action": "page.back"}
        pages["shortcuts"] = [{"mods": ["ctrl"], "key": "1", "bind": {"action": "page.back"}}]
        pages["home"]["top"] = {"action": "page.open", "page": "settings"}
        draft = {"revision": menu["revision"], "action": "apply", "draft": json.dumps(pages)}
        self.assertEqual((await room.buttons(draft)).status, 200)

        async def tap(y):
            frame = await room.dial.frame({})
            event = {"version": frame["version"], "gesture": f"touch 233 {y} 233 {y}"}
            self.assertEqual((await room.input(event, False)).status, 200)
            return room.dial.page

        self.assertEqual(await tap(55), "settings")
        self.assertEqual(await tap(411), "home")
        self.assertEqual(await tap(411), "scenes")
        self.assertEqual(await tap(411), "settings")
        await room.dial.frame({"denon": {"on": False}})  # Readings refresh between taps.
        self.assertEqual(await tap(411), "scenes")
        frame = await room.dial.frame({})
        await room.input(
            {"version": frame["version"], "modifier": "ctrl", "shift": False, "usage": 30}, False
        )
        self.assertEqual(room.dial.page, "home")
        room.dispatch.assert_not_called()

    async def test_keypad_moved_control_and_local_exit(self):
        room = self.open_room()
        menu = json.loads((await room.buttons()).body)
        pages = menu["pages"]
        pad = pages["keypad"]
        pad["regions"]["top_right"] = {"center": [159, -94], "radius": 35}
        pad.update(done={"action": "page.back"}, transport="none")
        draft = {"revision": menu["revision"], "action": "apply", "draft": json.dumps(pages)}
        self.assertEqual((await room.buttons(draft)).status, 200)
        await room.dial.board.close()
        room = self.open_room()
        readings = {
            "denon": {"on": True, "input": "MPLAY"},
            "shield": {"on": True, "app_id": "example.player"},
        }

        async def send(physical=False, **form):
            await room.dial.frame(readings)
            await room.dial.apply(readings, input_event(form, physical), room.dispatch)

        await send(page="settings")
        await send(page="keypad")
        commands = room.dial.current["commands"]
        self.assertTrue(any(c[:6] == ["box", 357, 104, 70, 70, 35] for c in commands))
        await send(gesture="touch 345 139 345 139")
        await send(gesture="touch 233 411 233 411")
        room.dispatch.assert_not_called()
        await send(physical=True, gesture="touch 392 139 392 139")
        self.assertEqual(room.dial.page, "keypad")
        self.assertEqual(room.dispatch.await_args.args[0]["key"], "home")
        await send(gesture="touch 345 327 345 327")
        self.assertEqual(room.dispatch.await_args.args[0]["key"], "next")
        await send(gesture="touch 233 55 233 55")
        self.assertEqual(room.dial.page, "settings")
        self.assertEqual(room.dispatch.await_count, 2)

    async def test_saved_ir_is_preview_only(self):
        room = self.open_room()
        menu = json.loads((await room.buttons()).body)
        sample = json.loads((ROOT / "ir-buttons.example.json").read_bytes())["pages"]["home"]
        pages = menu["pages"]
        pages["home"]["top"] = sample["top"]
        draft = {"revision": menu["revision"], "action": "preview", "draft": json.dumps(pages)}
        layout = json.loads((await room.buttons(draft)).body)
        self.assertIn("AVR info", json.dumps(layout["Home"]))
        self.assertEqual((await room.buttons({**draft, "action": "apply"})).status, 200)
        frame = await room.dial.frame({})
        self.assertEqual(frame["commands"], layout["Home"][0])
        event = {"version": frame["version"], "gesture": "touch 233 53 233 53"}
        self.assertEqual((await room.input(event, False)).status, 200)
        self.assertIn("No signal sent", room.dial.current["output"][-1])
        self.assertIn(sample["top"]["ir"]["button"], room.dial.current["output"][-1])
        menu = json.loads((await room.buttons()).body)
        self.assertEqual(menu["pages"], pages)
        pages["home"]["top"] = sample["right"]  # Private IR capture.
        invalid = {"action": "apply", "revision": menu["revision"], "draft": json.dumps(pages)}
        self.assertEqual((await room.buttons(invalid)).status, 422)
        room.dispatch.assert_not_called()

    async def test_readings_validation_and_reassignment(self):
        self.profile.set("denon", {"host": "192.0.2.21"})
        room = self.open_room()
        seen = {
            "on": True,
            "db": -50,
            "muted": False,
            "input": "BD",
            "sound": "AUTO",
            "signal": {"codec": "Dolby Digital", "compression": "Low", "loudness": True},
        }
        room.devices.last["denon"] = Sample(seen)
        menu = json.loads((await room.buttons()).body)
        avr = menu["devices"]["denon"]
        self.assertEqual(avr["compression"]["current"], "Low")
        self.assertNotIn("blocked", avr["compression"])
        self.assertEqual(avr["mute"]["current"], "Unmuted")
        request = {"action": "apply", "revision": menu["revision"]}
        for invalid in (
            '{"home":{},"home":{}}',
            '{"home":{"bottom":"none"}}',
            '{"home":{"center":{"device":"denon","action":"compression","value":"medium"}}}',
        ):
            self.assertEqual((await room.buttons({**request, "draft": invalid})).status, 422)
        seen["signal"]["codec"] = "PCM"
        room.devices.last["denon"] = Sample(seen)
        changed = json.loads((await room.buttons()).body)
        self.assertEqual(changed["revision"], menu["revision"])
        self.assertEqual(changed["devices"]["denon"]["compression"]["blocked"]["medium"], "PCM")
        room.profile.set("denon", {"host": "192.0.2.22"})
        self.assertEqual((await room.buttons({**request, "draft": "{}"})).status, 409)
        room.dispatch.assert_not_called()
