"""Room files, Webmin and the same partition read by the live P4 application."""

import base64
import hashlib
import json
import shutil
import stat
import struct
import subprocess
import time
import unittest
import zlib
from copy import deepcopy
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from room_fixture import WIFI, RoomTest

from desktop.remotes.pack import CAPACITY, ROLES
from desktop.remotes.trace import trace
from desktop.room_pc import app, portal
from desktop.room_pc.emulator.p4 import IMAGE, launch_args
from desktop.room_pc.emulator.wheel import LiveDial
from desktop.room_pc.errors import Problem, SettingsError
from desktop.room_pc.storage.handsets import CHECKER
from desktop.room_pc.storage.profile import Profile
from desktop.room_pc.storage.remote_views import RemoteViews
from desktop.room_pc.storage.usb_files import USB_TOOL, publish

HEART = {"action": {"action": "remote.key", "key": "settings"}}


def records(data):
    magic, *lengths = struct.unpack_from("<4s4I", data)
    assert magic == b"RMT2"
    offset = 20
    for role, length in zip(ROLES, lengths, strict=True):
        if length:
            (total,) = struct.unpack_from("<I", data, offset)
            payload = zlib.decompress(data[offset + 4 : offset + length])
            assert len(payload) == total
            (size,) = struct.unpack_from("<I", payload)
            yield role, json.loads(payload[4 : 4 + size]), payload[4 + size :]
        offset += length
    assert offset == len(data)


@unittest.skipUnless(USB_TOOL.exists() and CHECKER.exists(), "Build the room helpers first")
class RemoteTests(RoomTest):
    def setUp(self):
        super().setUp()
        self.room = app.Room(self.profile)
        self.addAsyncCleanup(self.room.close_watch, None)
        self.dial = self.room.dial
        self.assertFalse(self.dial.remote_error)
        self.selected = self.dial.settings["remotes"]
        self.room_file = self.profile.usb / "room.jsonc"
        self.tv = self.dial.handsets / "lg-ai-mr26ga-us"

    async def post(self, form, owner=None, action="remote-settings"):
        return await self.room.api(
            SimpleNamespace(
                method="POST",
                match_info={"action": action},
                secure=owner is not None,
                cookies={portal.COOKIE: owner},
                json=AsyncMock(return_value=form),
            )
        )

    @staticmethod
    def selection(remotes, px=58):
        return {"remotes": remotes, "remote_min_button_px": px, "roku_ir": None}

    def test_views_follow_the_profile_and_revision(self):
        views = RemoteViews(self.path)
        view = {"scale": 1.25, "x": 0.52, "y": 0.28}
        tv = self.selected["tv"]
        views.remember("tv", tv, view)
        reopened = RemoteViews(self.path)
        self.assertEqual(reopened.selected({"tv": {**tv, "mode": "ir_only"}}), {"tv": view})
        self.assertEqual(reopened.selected({"tv": {**tv, "revision": 2}}), {})
        self.assertEqual(reopened.selected({"tv": {**tv, "profile": "other"}}), {})
        views.file.write_bytes(b"invalid")
        self.assertEqual(RemoteViews(self.path).selected(self.selected), {})

    async def test_bad_or_replaced_views_are_ignored(self):
        revision = json.loads((await self.post({}, action="remote-view")).body)["revision"]
        view = {"x": 0.5, "y": 0.7, "scale": 1.25}
        form = {"revision": revision, "role": "shield", "view": view}
        for invalid in ({"scale": 2.1}, {"x": True}, {"y": -1}, {"key": "power"}):
            response = await self.post({**form, "view": {**view, **invalid}}, "phone", "remote-position")
            self.assertEqual(response.status, 400)
        self.dial.links_changed()
        self.assertEqual((await self.post(form, "phone", "remote-position")).status, 409)
        self.assertFalse(self.dial.views.file.exists())

    @unittest.skipUnless(IMAGE.is_file(), "Build the live P4 first")
    async def test_remote_views_sync_and_survive_a_fresh_puck(self):
        async def gesture(value, *, physical=False):
            shown = await self.dial.frame({})
            response = await self.room.input({"version": shown["version"], "gesture": value}, physical)
            self.assertEqual(response.status, 200, response.text)
            return json.loads(response.body)["dial"]

        def image(frame):
            return next(c[1:6] for c in frame["commands"] if c[0] == "handset")

        async def webmin(role, view):
            revision = self.dial.current["handsets"]["revision"]
            form = {"role": role, "view": view, "revision": revision}
            response = await self.post(form, "phone", "remote-position")
            self.assertEqual(response.status, 200, response.text)
            return json.loads(response.body)["dial"]

        before = self.room_file.read_bytes()
        await gesture("touch 307 75 307 75")
        await gesture("touch 336 130 336 130", physical=True)
        await gesture("touch 329 77 329 77")
        moved = await gesture("touch 255 300 150 200", physical=True)
        left, top, width, height, role = image(moved)
        self.assertEqual(role, "tv")
        tv = moved["handsets"]["views"]["tv"]
        self.assertAlmostEqual(tv["x"], (233 - left) / width)
        self.assertAlmostEqual(tv["y"], (233 - top) / height)
        self.assertEqual(tv["scale"], 1.5)

        shield = {"scale": 1.375, "x": 0.4, "y": 0.7}
        untouched = await webmin("shield", shield)
        self.assertEqual(untouched["version"], moved["version"])
        self.assertEqual(image(untouched), image(moved))
        changed = await webmin("tv", {"scale": 1.2, "x": 0.52, "y": 0.28})
        self.assertNotEqual(changed["version"], moved["version"])
        left, top, width, height, _ = image(changed)
        self.assertEqual((left, width), (-48, 540))
        self.assertAlmostEqual(top, 233 - 0.28 * height, delta=0.5)
        turned = await gesture("turn 2", physical=True)
        self.assertEqual(image(turned)[1], top - 96)

        await self.dial.board.close()
        self.room = app.Room(Profile(self.path))
        self.addAsyncCleanup(self.room.close_watch, None)
        self.dial = self.room.dial
        await gesture("touch 307 75 307 75")
        restored = await gesture("touch 336 130 336 130")
        self.assertEqual(image(restored), image(turned))
        await gesture("touch 137 77 137 77")
        await gesture("touch 307 75 307 75")
        other = await gesture("touch 336 336 336 336")
        left, top, width, height, role = image(other)
        self.assertEqual((role, left, width), ("shield", 73, 319))
        # A saved position over the empty grip stops at the last key.
        # Clamping on the round screen preserves the original phone view.
        limits = next(c[8] for c in other["commands"] if c[0] == "handset")
        self.assertEqual(top, limits[2])
        self.assertGreater(top, 233 - 0.7 * height)
        self.assertEqual(other["handsets"]["views"], turned["handsets"]["views"])
        self.assertEqual(other["handsets"]["views"]["shield"], shield)
        self.assertEqual(before, self.room_file.read_bytes())
        self.assertEqual(other["output"], [])

    async def test_routes_persist_and_binding_must_exist(self):
        before = self.room_file.read_bytes()
        changed = deepcopy(self.selected)
        choice = changed["tv"]
        choice.update(
            mode="ip_first",
            ir={"destination": "infrared.closet", "device": "tv", "commands": {"typo": "menu"}},
        )
        form = {"previous": self.selection(self.selected), "selected": self.selection(changed)}
        with self.assertRaises(SettingsError):
            await self.post(form)
        self.assertEqual(before, self.room_file.read_bytes())
        choice["ir"]["commands"] = {"home": "Main"}
        choice["overrides"] = {"heart": {"action": {"action": "receiver.input", "value": "BD"}}}
        self.assertEqual((await self.post(form)).status, 200)
        self.assertEqual(changed, LiveDial(Profile(self.path)).settings["remotes"])
        display = json.loads((await self.post({}, action="remote-view")).body)
        self.assertEqual(set(display["profiles"]), set(changed))
        self.assertNotIn("infrared.closet", json.dumps(display))
        self.assertNotIn("action", display["profiles"]["tv"]["buttons"][0])
        self.assertEqual((await self.post({}, "locked", "ir-destinations")).status, 403)
        await self.post({"previous": self.selection(changed), "selected": self.selection(self.selected)})
        self.assertNotEqual(
            display["revision"], json.loads((await self.post({}, action="remote-view")).body)["revision"]
        )

    async def test_ir_list_requires_setup_access_until_the_reply(self):
        lan = self.room.lan
        lan.site, lan.wifi, lan.checked_at = object(), WIFI, time.monotonic()
        lan.sessions = {"phone": lan.checked_at + 60}
        entity = {"entity_id": "infrared.closet"}
        before = self.room_file.read_bytes()
        with patch.object(app, "ir_catalog", AsyncMock(return_value={"devices": {"disc": ["play"]}})) as read:
            self.assertEqual((await self.post(entity, "phone", "ir-commands")).status, 403)
            lan.pairing_owner = "phone"
            self.assertEqual(
                (await self.post({**entity, "command": "play"}, "phone", "ir-commands")).status, 400
            )
            read.assert_not_awaited()
            response = await self.post(entity, "phone", "ir-commands")
            self.assertEqual(json.loads(response.body), read.return_value)
            read.assert_awaited_once_with(self.room.devices, self.room.active_wifi(), "infrared.closet")

            async def replace_link(*_):
                self.profile.data["home_assistant"] = {"origin": "https://replacement.invalid"}

            read.side_effect = replace_link
            self.assertEqual((await self.post(entity, "phone", "ir-commands")).status, 409)

            async def lock(*_):
                lan.pairing_owner = None

            read.side_effect = lock
            with self.assertRaisesRegex(Problem, "Pairing session ended"):
                await self.post(entity, "phone", "ir-commands")
        self.assertEqual(before, self.room_file.read_bytes())

    @unittest.skipUnless(IMAGE.is_file(), "Build the live P4 first")
    async def test_roku_keypad_uses_the_working_file_without_repacking_handsets(self):
        previous = self.selection(self.selected)
        route = {"destination": "infrared.closet", "device": "Roku", "commands": {"up": "Up"}}
        selected = {**previous, "roku_ir": route}
        form = {"previous": previous, "selected": selected}
        self.assertEqual((await self.post(form, "viewer")).status, 403)
        initial = await self.dial.frame({})
        process = self.dial.board.process
        artwork = self.dial.board.remotes
        display = self.profile.usb / "display.jsonc"
        before = display.read_bytes()
        with patch.object(
            self.dial, "prepare_remotes", side_effect=AssertionError("Rebuilt unrelated artwork")
        ):
            reply = await self.post(form)
        self.assertEqual(reply.status, 200, reply.text)
        self.assertNotEqual(json.loads(reply.body)["dial"]["version"], initial["version"])
        self.assertIs(self.dial.board.process, process)
        self.assertEqual(self.dial.board.remotes, artwork)
        self.assertEqual(display.read_bytes(), before)
        self.assertEqual((await self.post(form)).status, 409)
        catalog = json.loads((await self.post({})).body)
        self.assertEqual(catalog["selected"], selected)
        self.assertIsNone(catalog["defaults"]["roku_ir"])
        self.assertEqual(LiveDial(Profile(self.path)).settings["roku_ir"], route)
        seen = {"denon": {"on": True, "input": "SAT/CBL"}, "ir_ready": True}
        self.assertEqual((await self.dial.frame(seen))["navigation"], "Roku / IR")

        saved = self.room_file.read_bytes()
        invalid = {**route, "commands": {"power": "Toggle"}}
        with self.assertRaises(SettingsError):
            await self.post({"previous": selected, "selected": {**selected, "roku_ir": invalid}})
        self.assertEqual(self.room_file.read_bytes(), saved)
        self.assertEqual(self.dial.settings["roku_ir"], route)
        restored = await self.post({"previous": selected, "selected": previous})
        self.assertEqual(restored.status, 200, restored.text)
        self.assertNotIn("roku_ir", LiveDial(Profile(self.path)).settings)
        self.assertEqual((await self.dial.frame(seen))["navigation"], "No player")

    async def test_remote_size_only_preserves_room_and_rejects_stale_edits(self):
        before = self.room_file.read_bytes()
        form = {"previous": self.selection(self.selected), "selected": self.selection(self.selected, 64)}
        self.assertEqual((await self.post(form)).status, 200)
        self.assertEqual(self.dial.settings["display"]["remote_min_button_px"], 64)
        self.assertEqual((await self.post(form)).status, 409)
        self.assertEqual(self.room_file.read_bytes(), before)
        with self.assertRaises(SettingsError):
            await self.post({"previous": form["selected"], "selected": self.selection({}, 0)})
        self.assertEqual(self.room_file.read_bytes(), before)

    def test_private_trace_keeps_outlines_without_the_photo(self):
        # An 8 by 8 opaque red PNG, in place of a user's private photograph.
        photo = self.path / "photo.png"
        photo.write_bytes(
            base64.b64decode(
                "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAEklEQVR4nGP8z8AARLjBCFEAAB0TD/lC6vFjAAAAAElFTkSuQmCC"
            )
        )
        outline = [[1, 1], [7, 1], [7, 7], [1, 7]]
        labels = self.path / "labels.json"
        labels.write_text(
            json.dumps(
                {
                    "imageWidth": 8,
                    "imageHeight": 8,
                    "imagePath": photo.name,
                    "shapes": [{"shape_type": "polygon", "label": "heart", "points": outline}],
                }
            )
        )
        trace(CHECKER, labels, photo, self.dial.handsets / "private-lg", "tv", "Test TV")
        data = self.dial.prepare_remotes(
            {"tv": {"profile": "private-lg", "revision": 1, "overrides": {"heart": HEART}}}
        )
        [(role, doc, svg)] = list(records(data))
        self.assertEqual(role, "tv")
        self.assertEqual(doc["buttons"][0]["polygon"], outline)
        self.assertEqual(svg, (self.dial.handsets / "private-lg/face.svg").read_bytes())
        self.assertIn(b'points="1,1 7,1 7,7 1,7"', svg)
        self.assertNotIn(b"<image", svg)
        self.assertNotIn(photo.read_bytes(), data)

    def test_restart_uses_only_a_matching_installed_pack(self):
        image = self.tv / "face.svg"
        image.write_bytes(b"<svg>")
        recovered = LiveDial(Profile(self.path))
        self.assertIn("last working", recovered.remote_error)
        self.assertEqual(recovered.board.remotes, self.dial.board.remotes)
        self.assertEqual(image.read_bytes(), b"<svg>")

        # An old hit map must never operate a newly assigned key.
        changed = deepcopy(self.selected)
        changed["tv"]["overrides"] = {"heart": HEART}
        self.dial.drive.write("remotes", changed)
        self.assertFalse(LiveDial(Profile(self.path)).board.remotes)
        self.dial.drive.write("remotes", self.selected)
        # Losing a single edited file must not silently replace it with
        # a stock half. A damaged recovery record disables the remote.
        image.unlink()
        self.assertEqual(LiveDial(Profile(self.path)).board.remotes, self.dial.board.remotes)
        self.assertFalse(image.exists())
        stored = self.dial.partition.file
        stored.write_bytes(stored.read_bytes()[:-1])
        self.assertFalse(LiveDial(Profile(self.path)).board.remotes)

    def test_restart_before_and_after_remote_replacement(self):
        original = self.dial.board.remotes
        profile = self.tv / "profile.jsonc"
        profile.write_bytes(profile.read_bytes().replace(b"Custom key (heart)", b"Favorites"))
        with patch("desktop.room_pc.storage.remote_partition.save", side_effect=OSError):
            candidate = LiveDial(Profile(self.path))
        self.assertIn("recovery copy", candidate.remote_error)
        self.assertNotEqual(original, candidate.board.remotes)
        self.assertEqual(candidate.partition.recover(self.selected), original)
        installed = LiveDial(Profile(self.path))
        profile.write_bytes(b"truncated")
        self.assertEqual(LiveDial(Profile(self.path)).board.remotes, installed.board.remotes)

    async def restore_tv_form(self):
        catalog = json.loads((await self.post({})).body)
        name = self.tv.name
        return {
            "previous": catalog["selected"],
            "selected": deepcopy(catalog["selected"]),
            "restore": {name: catalog["originals"][name]["version"]},
        }

    @unittest.skipUnless(IMAGE.is_file(), "Build the live P4 first")
    async def test_webmin_restores_one_pair_and_keeps_assignments(self):
        changed = deepcopy(self.selected)
        changed["tv"]["overrides"] = {"heart": HEART}
        await self.post({"previous": self.selection(self.selected), "selected": self.selection(changed)})
        installed = self.dial.board.remotes
        saved_room = self.room_file.read_bytes()
        self.profile.set("tv", {"host": "192.168.1.7", "key": "test-link"})
        saved_links = self.profile.file.read_bytes()
        private = self.dial.handsets / "private-lg"
        private.mkdir()
        (private / "face.svg").write_bytes(b"private artwork")
        (self.tv / "face.svg").write_bytes(b"partial")
        (self.tv / "profile.jsonc").write_bytes(b"partial map")

        # Boot a fresh P4 on the matching saved partition, then open the editor.
        await self.dial.board.close()
        self.room.load_settings()
        self.dial = self.room.dial
        self.assertEqual(self.dial.board.remotes, installed)
        frame = await self.dial.frame({})
        self.assertIn("tv", frame["handsets"]["roles"])
        # Open the recovered drawing on the P4. The custom heart is assigned
        # to Settings, but no TV is online, so only the hit test runs.
        for point in ("307 75", "336 130", "357 168"):
            response = await self.room.input(
                {"version": frame["version"], "gesture": f"touch {point} {point}"}, True
            )
            self.assertEqual(response.status, 200, response.text)
            result = json.loads(response.body)
            frame = result["dial"]
        self.assertEqual(frame["page"], "handset")
        self.assertEqual(result["message"], "API unavailable")
        self.assertIn("tv / heart", frame["output"][-1])
        form = await self.restore_tv_form()
        self.assertEqual((self.tv / "face.svg").read_bytes(), b"partial")
        self.assertEqual((await self.post(form, "viewer")).status, 403)
        self.assertEqual((await self.post(form)).status, 200)
        self.assertFalse(self.dial.remote_error)
        self.assertEqual(self.room_file.read_bytes(), saved_room)
        self.assertEqual(self.profile.file.read_bytes(), saved_links)
        self.assertEqual((private / "face.svg").read_bytes(), b"private artwork")
        for name in ("face.svg", "profile.jsonc"):
            path = self.tv / name
            self.assertEqual(path.read_bytes(), path.with_suffix(".template" + path.suffix).read_bytes())
        fresh = LiveDial(Profile(self.path))
        self.assertFalse(fresh.remote_error)
        self.assertEqual(fresh.board.remotes, installed)
        self.assertNotIn(self.tv.name, json.loads((await self.post({})).body)["originals"])

    async def test_stale_or_interrupted_factory_restore_preserves_both_files(self):
        profile = self.tv / "profile.jsonc"
        image = self.tv / "face.svg"
        original = self.dial.board.remotes
        image.write_bytes(b"bad image")
        form = await self.restore_tv_form()
        profile.write_bytes(b"later edit")
        with self.assertRaisesRegex(SettingsError, "changed"):
            await self.post(form)
        form = await self.restore_tv_form()
        with self.assertRaises(SettingsError):
            await self.post({**form, "restore": {"../outside": "invalid"}})

        # A failure replacing the second file must also roll back the first.
        def fail_second(path, data):
            if path == profile:
                raise OSError("write interrupted")
            publish(path, data)

        with patch("desktop.room_pc.storage.handsets.publish", fail_second), self.assertRaises(OSError):
            await self.post(form)
        self.assertEqual(image.read_bytes(), b"bad image")
        self.assertEqual(profile.read_bytes(), b"later edit")
        self.assertEqual(self.dial.board.remotes, original)
        self.assertEqual(LiveDial(Profile(self.path)).board.remotes, original)

    def test_templates_and_usb_reload(self):
        self.assertNotIn("disc", self.selected)
        template = self.tv / "profile.template.jsonc"
        profile = self.tv / "profile.jsonc"
        self.assertFalse(template.stat().st_mode & stat.S_IWRITE)
        self.assertEqual(profile.read_bytes(), template.read_bytes())
        original = template.read_bytes()
        template.chmod(stat.S_IWRITE)
        template.write_bytes(b"damaged")
        profile.write_bytes(original.replace(b"Custom key (heart)", b"Favorites"))
        self.room_file.write_text(self.room_file.read_text().replace("shield-2019", "missing"))
        with self.assertRaises(SettingsError):
            self.dial.prepare_remotes({"tv": {"profile": "../tv", "revision": 1}})
        broken = LiveDial(Profile(self.path))
        self.assertTrue(broken.remote_error)
        self.assertFalse(broken.board.remotes)
        self.assertEqual(template.read_bytes(), original)
        shutil.copyfile(self.profile.usb / "room.template.jsonc", self.room_file)
        restored = LiveDial(Profile(self.path))
        maps = {role: doc for role, doc, _ in records(restored.board.remotes)}
        self.assertEqual(maps["tv"]["buttons"][1]["label"], "Favorites")
        self.assertEqual(restored.settings["remotes"], self.selected)

    async def test_bad_pair_and_interrupted_edit_leave_the_live_pack(self):
        original = self.dial.board.remotes
        image = self.tv / "face.svg"
        image.write_bytes(image.read_bytes()[:180])
        with self.assertRaises(SettingsError):
            await self.room.reload_settings()
        self.assertEqual(self.room.dial.board.remotes, original)
        shutil.copyfile(self.tv / "face.template.svg", image)
        before = self.room_file.read_bytes()
        for overrides in (
            {"missing": HEART},
            {"heart": {"action": {"action": "receiver.input", "value": "HDMI3"}}},
            {"heart": {"unavailable": "No", "polygon": []}},
        ):
            changed = deepcopy(self.selected)
            changed["tv"]["overrides"] = overrides
            with self.assertRaises(SettingsError):
                await self.post(
                    {"previous": self.selection(self.selected), "selected": self.selection(changed)}
                )
        self.assertEqual(self.room_file.read_bytes(), before)
        self.room_file.write_bytes(b"// manual edit\n" + before)
        with self.assertRaisesRegex(SettingsError, "changed on disk"):
            await self.post({"previous": self.selection(self.selected), "selected": self.selection({})})
        self.assertEqual(self.room.dial.board.remotes, original)

    @unittest.skipUnless(IMAGE.is_file(), "Build the live P4 first")
    async def test_webmin_select_and_restore(self):
        self.assertEqual((await self.post({}, "viewer")).status, 403)
        lan = self.room.lan
        lan.site, lan.wifi, lan.checked_at = object(), WIFI, time.monotonic()
        lan.sessions = {"phone": lan.checked_at + 60}
        lan.pairing_owner = "phone"
        catalog = json.loads((await self.post({}, "phone")).body)
        self.assertEqual(len(catalog["profiles"]), 6)
        self.assertEqual(catalog["selected"], self.selection(self.selected))
        changed = deepcopy(self.selected)
        self.assertTrue(changed["tv"]["hide_app_buttons"])
        changed["tv"]["hide_app_buttons"] = False
        changed["tv"]["overrides"] = {"heart": HEART, "netflix": HEART}
        changed["disc"] = {"profile": "panasonic-n2qaya000217", "revision": 1}
        form = {"previous": catalog["selected"], "selected": self.selection(changed, 71)}
        saved = json.loads((await self.post(form, "phone")).body)
        self.assertIn("dial", saved)
        drawings = json.loads((await self.post({}, "phone", "remote-view")).body)
        self.assertEqual(set(drawings["profiles"]), set(changed))
        self.assertIn("Netflix", [b["label"] for b in drawings["profiles"]["tv"]["buttons"]])
        self.assertNotIn("Netflix", [b["label"] for b in drawings["profiles"]["shield"]["buttons"]])
        self.assertCountEqual(saved["dial"]["handsets"]["roles"], changed)
        self.assertEqual(saved["dial"]["handsets"]["revision"], drawings["revision"])
        self.assertNotIn("data:image", json.dumps(saved))
        self.dial.links_changed()
        relinked = json.loads((await self.room.live_state(False)).body)
        self.assertNotEqual(relinked["dial"]["handsets"]["revision"], drawings["revision"])
        self.assertEqual((await self.post(form)).status, 409)
        reboot = LiveDial(Profile(self.path))
        self.assertEqual(reboot.settings["remotes"], changed)
        self.assertEqual(reboot.settings["display"]["remote_min_button_px"], 71)
        self.assertEqual(self.dial.board.remotes, reboot.board.remotes)
        maps = {role: doc for role, doc, _ in records(reboot.board.remotes)}
        heart = next(b for b in maps["tv"]["buttons"] if b["id"] == "heart")
        self.assertEqual(heart["action"], HEART["action"])
        self.assertNotIn("unavailable", heart)
        hide = deepcopy(form["selected"])
        hide["remotes"]["tv"]["hide_app_buttons"] = True
        self.assertEqual((await self.post({"previous": form["selected"], "selected": hide})).status, 200)
        hidden = LiveDial(Profile(self.path))
        self.assertEqual(hidden.settings["remotes"]["tv"]["overrides"]["netflix"], HEART)
        tv = next(doc for role, doc, _ in records(hidden.board.remotes) if role == "tv")
        self.assertNotIn("netflix", [b["id"] for b in tv["buttons"]])
        private = self.dial.handsets / "private"
        private.mkdir()
        (private / "notes").write_bytes(b"keep")
        await self.post({"previous": hide, "selected": catalog["defaults"]})
        restored = LiveDial(Profile(self.path)).settings
        self.assertEqual(restored["remotes"], self.selected)
        self.assertEqual(restored["display"]["remote_min_button_px"], 58)
        self.assertEqual((private / "notes").read_bytes(), b"keep")

    @unittest.skipUnless(IMAGE.is_file(), "Build the live P4 first")
    def test_device_decodes_each_record_and_isolates_damage(self):
        choices = {**self.selected, "disc": {"profile": "panasonic-n2qayb001206", "revision": 1}}
        pack = self.dial.prepare_remotes(choices)
        self.assertLess(len(pack), CAPACITY)
        path = self.path / "probe.bin"

        def boot(data):
            path.write_bytes(data)
            request = "".join(json.dumps({"measure_remote": role}) + "\n" for role in ROLES)
            response = subprocess.run(
                [*launch_args(), path], input=request, capture_output=True, check=True, text=True, timeout=90
            )
            ready, *stats = map(json.loads, response.stdout.splitlines())
            self.assertTrue(ready["ready"])
            return dict(zip(ROLES, stats, strict=True))

        stats = boot(pack)
        for role, doc, svg in records(pack):
            actual = stats[role]
            self.assertEqual(actual["id"], doc["id"])
            self.assertEqual(actual["buttons"], len(doc["buttons"]))
            source = (self.dial.handsets / doc["id"] / "face.svg").read_bytes()
            self.assertEqual(doc["image"]["sha256"], hashlib.sha256(svg).hexdigest())
            self.assertEqual(svg == source, role == "receiver")
            self.assertNotIn(b"key-netflix", svg)
            self.assertEqual(actual["svg_crc32"], zlib.crc32(svg))
            self.assertEqual(actual["svg_bytes"], len(svg))
            self.assertEqual(actual["polygons"], len(doc["buttons"]))
            self.assertEqual(actual["texts"], svg.count(b"<text "))
            self.assertGreater(actual["svg_us"], 0)
            self.assertLess(actual["peak_bytes"], doc["image"]["width"] * doc["image"]["height"] * 2)
        broken = boot(pack[:-1] + bytes([pack[-1] ^ 1]))
        self.assertEqual(broken["shield"]["error"], "Remote unavailable")
        self.assertEqual(broken["tv"]["svg_crc32"], stats["tv"]["svg_crc32"])
