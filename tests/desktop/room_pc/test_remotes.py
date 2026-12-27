"""Room files, Webmin and the same partition read by the live P4 application."""

import base64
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
from unittest.mock import AsyncMock

from room_fixture import WIFI, RoomTest

from desktop.remotes.pack import CAPACITY, ROLES
from desktop.remotes.trace import trace
from desktop.room_pc import app, portal
from desktop.room_pc.emulator.p4 import IMAGE, launch_args
from desktop.room_pc.emulator.wheel import LiveDial
from desktop.room_pc.errors import SettingsError
from desktop.room_pc.storage.handsets import CHECKER
from desktop.room_pc.storage.profile import Profile
from desktop.room_pc.storage.usb_files import USB_TOOL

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

    async def test_routes_persist_and_binding_must_exist(self):
        before = self.room_file.read_bytes()
        changed = deepcopy(self.selected)
        choice = changed["tv"]
        choice.update(
            mode="ip_first",
            ir={"destination": "infrared.closet", "device": "tv", "commands": {"typo": "menu"}},
        )
        form = {"previous": self.selected, "selected": changed}
        with self.assertRaises(SettingsError):
            await self.post(form)
        self.assertEqual(before, self.room_file.read_bytes())
        choice["ir"]["commands"] = {"home": "Main"}
        self.assertEqual((await self.post(form)).status, 200)
        self.assertEqual(changed, LiveDial(Profile(self.path)).settings["remotes"])
        display = json.loads((await self.post({}, action="remote-view")).body)
        self.assertEqual(set(display["profiles"]), set(changed))
        self.assertNotIn("infrared.closet", json.dumps(display))
        self.assertNotIn("action", display["profiles"]["tv"]["buttons"][0])
        self.assertEqual((await self.post({}, "locked", "ir-destinations")).status, 403)
        await self.post({"previous": changed, "selected": self.selected})
        self.assertNotEqual(
            display["revision"], json.loads((await self.post({}, action="remote-view")).body)["revision"]
        )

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
            {"heart": {"action": {"action": "receiver.input", "value": "BD"}}},
            {"heart": {"unavailable": "No", "polygon": []}},
        ):
            changed = deepcopy(self.selected)
            changed["tv"]["overrides"] = overrides
            with self.assertRaises(SettingsError):
                await self.post({"previous": self.selected, "selected": changed})
        self.assertEqual(self.room_file.read_bytes(), before)
        self.room_file.write_bytes(b"// manual edit\n" + before)
        with self.assertRaisesRegex(SettingsError, "changed on disk"):
            await self.post({"previous": self.selected, "selected": {}})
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
        self.assertEqual(catalog["selected"], self.selected)
        changed = deepcopy(self.selected)
        changed["tv"]["overrides"] = {"heart": HEART}
        changed["disc"] = {"profile": "panasonic-n2qaya000217", "revision": 1}
        form = {"previous": self.selected, "selected": changed}
        saved = json.loads((await self.post(form, "phone")).body)
        self.assertIn("dial", saved)
        drawings = json.loads((await self.post({}, "phone", "remote-view")).body)
        self.assertEqual(set(drawings["profiles"]), set(changed))
        self.assertCountEqual(saved["dial"]["handsets"]["roles"], changed)
        self.assertEqual(saved["dial"]["handsets"]["revision"], drawings["revision"])
        self.assertNotIn("data:image", json.dumps(saved))
        self.dial.links_changed()
        relinked = json.loads((await self.room.live_state(False)).body)
        self.assertNotEqual(relinked["dial"]["handsets"]["revision"], drawings["revision"])
        self.assertEqual((await self.post(form)).status, 409)
        reboot = LiveDial(Profile(self.path))
        self.assertEqual(reboot.settings["remotes"], changed)
        self.assertEqual(self.dial.board.remotes, reboot.board.remotes)
        maps = {role: doc for role, doc, _ in records(reboot.board.remotes)}
        heart = next(b for b in maps["tv"]["buttons"] if b["id"] == "heart")
        self.assertEqual(heart["action"], HEART["action"])
        self.assertNotIn("unavailable", heart)
        private = self.dial.handsets / "private"
        private.mkdir()
        (private / "notes").write_bytes(b"keep")
        await self.post({"previous": changed, "selected": catalog["defaults"]})
        self.assertEqual(LiveDial(Profile(self.path)).settings["remotes"], self.selected)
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
            self.assertEqual(svg, (self.dial.handsets / doc["id"] / "face.svg").read_bytes())
            self.assertEqual(actual["svg_crc32"], zlib.crc32(svg))
            self.assertEqual(actual["svg_bytes"], len(svg))
            self.assertEqual(actual["polygons"], len(doc["buttons"]))
            self.assertEqual(actual["texts"], svg.count(b"<text "))
            self.assertGreater(actual["svg_us"], 0)
            self.assertLess(actual["peak_bytes"], doc["image"]["width"] * doc["image"]["height"] * 2)
        broken = boot(pack[:-1] + bytes([pack[-1] ^ 1]))
        self.assertEqual(broken["shield"]["error"], "Remote unavailable")
        self.assertEqual(broken["tv"]["svg_crc32"], stats["tv"]["svg_crc32"])
