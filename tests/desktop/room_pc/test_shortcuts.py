"""Drive the firmware editor through real touch reports and Webmin gestures."""

import json
import unittest
from unittest.mock import AsyncMock

from room_fixture import RoomTest

from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.emulator.wheel import LiveDial, input_event
from desktop.room_pc.errors import SettingsError


@unittest.skipUnless(IMAGE.is_file(), "Build the live P4 firmware first")
class ShortcutTests(RoomTest):
    async def asyncSetUp(self):
        self.dial = LiveDial(self.profile)
        self.addAsyncCleanup(self.dial.board.close)
        self.dispatch = AsyncMock()
        self.pages = self.profile.usb / "pages/shortcuts.jsonc"
        self.original = self.pages.read_bytes()
        await self.dial.frame({})

    def labels(self):
        return [item[4] for item in self.dial.current["commands"] if item[0] == "text"]

    async def event(self, *, physical=False, **form):
        await self.dial.apply({}, input_event(form, physical), self.dispatch)
        self.dispatch.assert_not_called()
        self.assertFalse(self.dial.output)
        return self.labels()

    async def tap(self, row, *, physical=False):
        y = 411 if row == 4 else 143 + row * 60
        return await self.event(gesture=f"touch 233 {y} 233 {y}", physical=physical)

    async def test_create_learn_replace_and_remove(self):
        # Start on the panel. With no keyboard linked use the manual path.
        await self.event(page="settings")
        await self.event(gesture="turn -6", physical=True)
        await self.event(gesture="turn -3", physical=True)
        self.assertIn("Add shortcut", await self.tap(3, physical=True))
        for row, label in [
            (0, "Choose keys"),
            (1, "Modifier"),
            (0, "Key group"),
            (0, "Main key"),
            (0, "Pick device"),
            (0, "Denon"),
            (2, "Review"),
        ]:
            self.assertIn(label, await self.tap(row, physical=True))
        self.assertEqual(self.pages.read_bytes(), self.original)
        panel = await self.dial.panel()
        self.assertIn("Ctrl + 1", await self.tap(2, physical=True))
        self.assertNotEqual(panel, await self.dial.panel())
        medium = self.pages.read_bytes()
        self.assertIn(b'"medium"', medium)

        # Learn the same key in Webmin. A capture is never a request.
        for replace in (False, True):
            await self.tap(0)
            before = self.dial.current["version"]
            self.assertIn("Listening", await self.tap(0))
            self.assertNotEqual(before, self.dial.current["version"])
            self.assertIn("Pick device", await self.event(modifier="ctrl", usage=30, shift=False))
            await self.tap(0)
            conflict = await self.tap(3)
            self.assertIn("Compression Medium", conflict)
            self.assertIn("Compression High", conflict)
            self.assertEqual(self.pages.read_bytes(), medium)
            if not replace:
                await self.tap(2)  # Keep existing
                self.assertEqual(self.pages.read_bytes(), medium)
                continue
            self.assertIn("Save shortcut", await self.tap(3))
            self.assertEqual(self.pages.read_bytes(), medium)
            self.assertIn("Compression High", await self.tap(2))

        await self.dial.board.close()
        await self.dial.frame({})
        guide = await self.event(guide=True)
        self.assertIn("Compression High", guide)
        self.assertIn("Hold Ctrl", await self.event(gesture="turn -2"))
        await self.event(guide=False)
        self.assertEqual(self.dial.page, "home")
        await self.event(page="shortcuts")
        await self.tap(1)
        await self.tap(3)
        self.assertIn("Add shortcut", await self.tap(2))
        self.assertEqual(self.pages.read_bytes(), self.original)

    async def dial_actions(self, chord):
        await self.event(page="shortcuts")
        await self.tap(0)
        await self.tap(0)
        self.assertIn("Dial and scenes", await self.event(**chord))
        return await self.tap(2)

    async def test_favorites_shortcut_works_with_player_navigation_off(self):
        await self.event(follow=False)
        chord = {"modifier": "ctrl", "usage": 9, "shift": False}
        self.assertIn("Favorites", await self.dial_actions(chord))
        self.assertIn("Review", await self.tap(0))
        await self.tap(2)
        saved = self.dial.settings["pages"]["shortcuts"][0]
        self.assertEqual(saved["bind"], {"action": "page.open", "page": "favorites"})
        await self.event(page="home")
        await self.event(**chord)
        self.assertEqual(self.dial.page, "favorites")
        await self.event(usage=0x29)
        self.assertEqual(self.dial.page, "home")

    async def test_named_scene_survives_reorder(self):
        chord = {"modifier": "ctrl", "usage": 30, "shift": False}
        await self.dial_actions(chord)
        self.assertIn("Scene / Shield", await self.event(gesture="turn -3"))
        self.assertIn("Review", await self.tap(3))
        await self.tap(2)
        saved = self.dial.settings["pages"]["shortcuts"][0]
        self.assertEqual(saved["bind"], {"action": "scene.select", "scene": "shield"})
        scenes = self.dial.settings["scenes"]
        shield = next(scene for scene in scenes if scene["id"] == "shield")
        del shield["input"]
        shield["ensure"] = {"receiver.input": "MPLAY"}
        await self.dial.board.close()
        (self.profile.usb / "scenes.jsonc").write_text(json.dumps(scenes[::-1]))
        dial = LiveDial(self.profile)
        self.addAsyncCleanup(dial.board.close)
        await dial.frame({})
        await dial.apply({}, input_event(chord, False), self.dispatch)
        self.dispatch.assert_not_called()
        self.assertEqual(dial.scene["id"], "shield")
        self.assertEqual(dial.scene["state"], "pending")

    async def test_change_keys_and_action_with_configured_room(self):
        await self.dial.board.close()
        path = self.profile.usb / "room.jsonc"
        room = json.loads(
            "\n".join(line for line in path.read_text().splitlines() if not line.startswith("//"))
        )
        room["switches"]["lamp"] = {"via": "home_assistant", "label": "Reading lamp"}
        room["lighting_scenes"] = {"movie_lights": {"label": "Movie lights"}}
        path.write_text(json.dumps(room))
        self.dial = LiveDial(self.profile)
        self.addAsyncCleanup(self.dial.board.close)
        await self.dial.frame({})
        await self.event(page="shortcuts")
        await self.tap(0)
        await self.tap(0)
        self.assertIn("Home Assistant", await self.event(modifier="ctrl", usage=15, shift=False))
        targets = await self.tap(1)
        self.assertIn("Reading lamp On", targets)
        self.assertIn("Reading lamp Off", targets)
        self.assertIn("Lights / Movie lights", targets)
        self.assertFalse(any("Plug" in label for label in targets))  # Guarded subwoofer outlets
        await self.tap(0)
        await self.tap(2)
        self.assertEqual(self.dial.settings["pages"]["shortcuts"][0]["bind"]["target"], "lamp")

        await self.tap(1)
        await self.tap(1)  # Change action
        await self.tap(1)
        self.assertIn("Ctrl + L", await self.tap(2))
        await self.tap(2)
        await self.tap(1)
        await self.tap(2)  # Change keys
        await self.tap(0)
        self.assertIn("Review", await self.event(modifier="alt", usage=16, shift=True))
        saved = await self.tap(2)
        self.assertIn("Alt + Shift + M", saved)
        self.assertNotIn("Ctrl + L", saved)
        action = {"device": "home_assistant", "action": "activate_scene", "target": "movie_lights"}
        self.assertEqual(
            self.dial.settings["pages"]["shortcuts"],
            [{"mods": ["alt", "shift"], "key": "m", "bind": action}],
        )

    async def test_cancel_and_disk_conflict(self):
        await self.event(page="shortcuts")
        await self.tap(0)
        await self.tap(0)
        self.assertIn("Choose keys", await self.event(usage=41))
        self.assertIn("Add shortcut", await self.tap(4))
        self.assertEqual(self.pages.read_bytes(), self.original)
        for row in (0, 0):
            await self.tap(row)
        await self.event(usage=15, modifier="alt", shift=True)
        await self.tap(0)
        self.assertIn("Alt + Shift + L", await self.tap(2))
        manual = "// external edit\n" + json.dumps(self.dial.settings["pages"]["shortcuts"])
        self.pages.write_text(manual)
        with self.assertRaisesRegex(SettingsError, "changed on disk"):
            await self.tap(2)
        self.assertEqual(self.pages.read_text(), manual)
        await self.dial.frame({})
        self.assertFalse(self.dial.settings["pages"]["shortcuts"])
