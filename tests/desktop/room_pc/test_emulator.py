import json
import secrets
import shutil
import stat
import time
import unittest
from unittest.mock import patch

import aiohttp
from aiohttp import web
from room_fixture import ORIGIN, SWITCHES, WIFI, RoomTest

from desktop.firmware import webmin
from desktop.remotes.catalog import PROFILES
from desktop.room_pc import app, portal
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import controls, devices
from desktop.room_pc.equipment.monitor import Sample
from desktop.room_pc.errors import SettingsError
from desktop.room_pc.paths import ROOT
from desktop.room_pc.storage.credentials import unseal
from desktop.room_pc.storage.profile import NVS_SIZE, Profile
from desktop.room_pc.storage.usb_files import FORMS, USB_TOOL, WHEEL, UsbFiles


class EmulatorTests(RoomTest):
    @unittest.skipUnless(USB_TOOL.exists(), "Build puck_usb first")
    def test_independent_page_edits(self):
        drive = UsbFiles(self.profile)
        folder = self.profile.usb / "pages"
        home = folder / "home.jsonc"
        keypad = folder / "keypad.jsonc"
        original = home.read_bytes()
        edited = "// desk edit\n" + keypad.read_text().replace("follow player", "off")
        keypad.write_text(edited)
        pages = drive.settings["pages"]
        changed = {**pages, "home": {**pages["home"], "center": "pause"}}
        # Preflight the whole save, even if the conflict is in the last page.
        with self.assertRaisesRegex(SettingsError, "pages/keypad.jsonc changed"):
            drive.write("pages", {**changed, "keypad": {**pages["keypad"], "keyboard": "off"}})
        self.assertEqual(home.read_bytes(), original)
        drive.write("pages", changed)
        self.assertEqual(keypad.read_text(), edited)
        self.assertEqual(UsbFiles(self.profile).settings["pages"]["home"]["center"], "pause")
        shutil.copy2(folder / "home.template.jsonc", home)
        restored = UsbFiles(self.profile).settings["pages"]
        self.assertTrue(home.stat().st_mode & stat.S_IWRITE)
        self.assertEqual(restored["home"], pages["home"])
        self.assertEqual(restored["keypad"]["keyboard"], "off")
        home.write_text("{")
        with self.assertRaisesRegex(SettingsError, "pages/home.jsonc"):
            UsbFiles(self.profile)

    @unittest.skipUnless(USB_TOOL.exists(), "Build puck_usb first")
    def test_local_setup_pages(self):
        UsbFiles(self.profile)
        folder = self.profile.usb / "pages/setup"
        menu = folder / "menu.jsonc"
        buttons = json.loads((ROOT / "src/defaults/pages/setup/menu.json").read_bytes())
        buttons[-1].update(center=[0, 184], size=[170, 46])
        edit = "// Local setup\n" + json.dumps(buttons)
        menu.write_text(edit)
        drive = UsbFiles(self.profile)
        self.assertNotIn("setup", drive.settings)
        self.assertIn("184", drive.rendered["pages/setup/menu.jsonc"])
        pages = drive.settings["pages"]
        drive.write("pages", {**pages, "home": {**pages["home"], "center": "pause"}})
        self.assertEqual(menu.read_text(), edit)
        self.assertIn("184", drive.rendered["pages/setup/menu.jsonc"])
        shutil.copy2(folder / "menu.template.jsonc", menu)
        restored = UsbFiles(self.profile)
        self.assertNotIn("184", restored.rendered["pages/setup/menu.jsonc"])
        self.assertEqual(restored.settings["pages"]["home"]["center"], "pause")
        self.assertTrue(menu.stat().st_mode & stat.S_IWRITE)

    @unittest.skipUnless(USB_TOOL.exists(), "Build puck_usb first")
    def test_setup_rejects_misleading_or_unreachable_controls(self):
        UsbFiles(self.profile)
        folder = self.profile.usb / "pages/setup"
        for name, slot, change in (
            ("menu", 0, {"center": [0, 12]}),  # Overlaps USB tool.
            ("menu", 0, {"center": [-215, 0]}),
            ("menu", 0, {"center": [0, -160]}),  # Covers the prompt.
            ("menu", 0, {"size": [170, 10]}),
            ("menu", 0, {"action": "approve"}),
            ("settings", 1, {"label": "Cancel"}),
            ("review", 1, None),  # Missing Cancel.
            ("review", 2, {"center": [0, 105]}),
            ("details", 0, {"center": [0, 128]}),  # Back would also hit Install.
        ):
            with self.subTest(name=name, change=change):
                path = folder / f"{name}.jsonc"
                buttons = json.loads((ROOT / f"src/defaults/pages/setup/{name}.json").read_bytes())
                if change is None:
                    buttons.pop(slot)
                else:
                    buttons[slot].update(change)
                path.write_text(json.dumps(buttons))
                with self.assertRaisesRegex(SettingsError, f"pages/setup/{name}.jsonc"):
                    UsbFiles(self.profile)
                shutil.copyfile(folder / f"{name}.template.jsonc", path)

    @unittest.skipUnless(IMAGE.exists(), "Build the live ESP32-P4 firmware first")
    async def test_live_room_files_and_guarded_input(self):
        room = app.Room(self.profile)
        self.assertNotIn("sim", room.state(True))
        self.assertNotIn("canCopy", room.state(True))
        self.assertIsNotNone(room.dial, room.settings_error)
        folder = self.profile.usb
        stems = ["display", "scenes", "room", "home_assistant"]
        defaults = ROOT / "src/defaults"
        stems.extend(
            p.relative_to(defaults).with_suffix("").as_posix() for p in (defaults / "pages").rglob("*.json")
        )
        expected = {stem + suffix for stem in stems for suffix in (".jsonc", ".template.jsonc")}
        for path in PROFILES.glob("*/profile.jsonc"):
            expected.update(
                f"remotes/{path.parent.name}/{name}"
                for name in ("profile.jsonc", "profile.template.jsonc", "face.svg", "face.template.svg")
            )
        files = {p.relative_to(folder).as_posix() for p in folder.rglob("*") if p.is_file()}
        self.assertEqual(files, expected | set(FORMS))
        for name in expected:
            prefix = "<svg " if name.endswith(".svg") else "//"
            self.assertTrue((folder / name).read_text().startswith(prefix), name)
            self.assertEqual(bool((folder / name).stat().st_mode & stat.S_IWRITE), ".template." not in name)
        await room.lan.set_password(WIFI, "first password")
        room.lan.sessions["old"] = time.monotonic() + 900
        await room.lan.set_password(WIFI, "second password")
        self.assertFalse(room.lan.sessions)
        verifier = webmin.validate(json.loads(Profile(self.path).admin.read_bytes()))
        self.assertEqual(webmin.encode(b"second password", verifier.split("$")[2]), verifier)
        self.assertNotIn("second password", self.profile.admin.read_text())

        pages = folder / "pages/home.jsonc"
        custom = room.dial.settings["pages"]
        custom["home"]["top"] = {"action": "page.open", "page": "settings"}
        button = {"device": "denon", "action": "compression", "value": "medium"}
        custom["home"]["right"] = button
        pages.write_text("// my pages\n/* remap */" + json.dumps(custom["home"]))
        pending = pages.read_bytes()
        display = folder / "display.jsonc"
        template = folder / "display.template.jsonc"
        original = template.read_bytes()
        await room.reload_settings()
        self.addAsyncCleanup(room.dial.board.close)

        async def send(local=True, **event):
            frame = await room.dial.frame(room.devices.readings())
            result = await room.input(dict(version=frame["version"], **event), local)
            self.assertEqual(result.status, 200)
            return json.loads(result.body)["dial"]

        async def tap(gesture):
            return await send(gesture=gesture)

        initial = await room.dial.frame({})
        self.assertGreater(initial["board"]["frames"], 0)
        self.assertTrue(any(cmd[0] == "text" and cmd[4] == "Medium" for cmd in initial["commands"]))
        pixels = await room.dial.panel()
        self.assertEqual(len(pixels), 466 * 466 * 2)
        self.assertGreater(len(set(pixels)), 4)
        other = await tap("touch 233 53 233 53")
        self.assertGreater(other["board"]["touches"], initial["board"]["touches"])
        self.assertNotEqual(pixels, await room.dial.panel())
        self.assertEqual(room.dial.page, "settings")

        def settings_position(frame):
            return next(cmd[5:] for cmd in frame["commands"] if cmd[0] == "list")

        # A partial row counts as a new input version. Neither drag changes a preference.
        before_drag = display.read_bytes()
        partial = await send(local=False, gesture="touch 233 315 233 292")
        self.assertEqual(settings_position(partial), [23, 300])
        self.assertNotEqual(other["version"], partial["version"])
        self.assertNotEqual(other["board"]["frames"], partial["board"]["frames"])
        moved = await tap("touch 233 290 233 273")
        self.assertEqual(settings_position(moved), [40, 300])
        self.assertGreater(moved["board"]["touches"], partial["board"]["touches"])
        self.assertEqual(settings_position(await tap("turn 1")), [20, 300])
        self.assertEqual(display.read_bytes(), before_drag)
        # Tapping a newly exposed fifth row uses the same scroll offset as the panel.
        before_audio = room.dial.settings["display"]["show_audio"]
        await send(local=False, gesture="touch 233 342 233 342")
        self.assertNotEqual(room.dial.settings["display"]["show_audio"], before_audio)
        await tap("touch 233 342 233 342")
        edge = await send(local=False, gesture="touch 233 283 465 0")
        self.assertEqual(settings_position(edge), [300, 300])
        self.assertEqual(settings_position(await tap("touch 233 105 233 425")), [0, 300])
        before = room.dial.settings["display"]["dark_after_seconds"]
        await tap("touch 233 143 233 143")
        self.assertIn(
            '"dark_after_seconds": ' + str(room.dial.settings["display"]["dark_after_seconds"]),
            display.read_text(),
        )
        self.assertEqual(pages.read_bytes(), pending)
        self.assertEqual(template.read_bytes(), original)
        restarted = app.Room(Profile(self.path))
        self.assertNotEqual(restarted.dial.settings["display"]["dark_after_seconds"], before)
        self.assertEqual(restarted.dial.settings["pages"]["home"]["top"], custom["home"]["top"])
        self.assertEqual(restarted.dial.settings["pages"]["home"]["right"], button)
        # Editor changes win over a pending menu write. A copied template may
        # bring its Windows read-only attribute with it.
        shutil.copy2(template, display)
        with self.assertRaises(SettingsError):
            await tap("touch 233 143 233 143")
        self.assertEqual(display.read_bytes(), original)
        template.chmod(stat.S_IWRITE)
        template.write_text("damaged")
        await room.reload_settings()
        self.assertTrue(display.stat().st_mode & stat.S_IWRITE)
        self.assertEqual(room.dial.settings["display"]["dark_after_seconds"], before)
        self.assertEqual(template.read_bytes(), original)
        self.assertFalse(template.stat().st_mode & stat.S_IWRITE)
        await send(page="settings")
        pages.write_text("{")
        with self.assertRaises(SettingsError):
            await room.reload_settings()
        self.assertEqual(room.dial.page, "settings")
        self.assertEqual(pages.read_text(), "{")

        await send(local=False, page="home")
        self.profile.set("denon", {"host": "192.168.1.10", "model": "AVR-X3900H"})
        room.monitor.wifi = WIFI
        room.wifi_checked = time.monotonic()
        room.dial.settings["volume_ceiling_db"] = -40
        room.dial.current = None
        shown = {"on": True, "input": "MPLAY", "db": -53.0, "muted": False, "sound": "Stereo"}
        room.devices.last["denon"] = Sample(shown)
        updated = {**shown, "db": -52.5}
        with patch.object(
            controls, "receiver", return_value={"level_result": "sent", "zone": updated}
        ) as receiver:
            ready = await room.dial.frame(room.devices.readings())
            old = ready["version"]
            pulses = ready["board"]["pulses"]
            moved = await tap("turn 1")
            self.assertEqual(moved["board"]["pulses"], pulses + 1)
            self.assertEqual(receiver.await_args.args[2]["db"], -52.5)
            self.assertEqual(room.devices.readings()["denon"], updated)
            self.assertEqual((await room.input({"version": old, "gesture": "turn 1"}, True)).status, 409)
            self.assertEqual(receiver.await_count, 1)
            receiver.return_value = {"level_result": "sent", "zone": shown}
            moved = await send(local=False, gesture="turn -1")
            self.assertEqual(moved["board"]["pulses"], pulses + 1)  # Webmin is a firmware gesture.
            self.assertEqual(receiver.await_args.args[2]["db"], -53.0)
            await room.dial.board.close()
            with self.assertRaises(SettingsError):
                await room.input({"version": moved["version"], "gesture": "turn 1"}, True)
            self.assertEqual(receiver.await_count, 2)

    @unittest.skipUnless(USB_TOOL.exists(), "Build puck_usb first")
    async def test_usb_migration_and_account_round_trip(self):
        # Before the USB folder, the Windows profile held four unannotated files.
        for name in WHEEL:
            if name == "pages":
                old = {"home": {"center": "pause"}}
            else:
                old = json.loads((ROOT / "src/defaults" / (name + ".json")).read_bytes())
            if name == "room":
                old.pop("demo")
            if name == "display":
                old["volume_ring"] = False
            (self.path / (name + ".json")).write_text(json.dumps(old))
        room = app.Room(self.profile)
        self.assertIsNotNone(room.dial, room.settings_error)
        self.assertFalse(room.dial.settings["display"]["volume_ring"])
        self.assertEqual(room.dial.settings["pages"]["home"]["center"], "pause")
        (self.path / "display.json").write_text("this old file is no longer consulted")
        folder = self.profile.usb
        account = folder / "home_assistant.jsonc"
        template = folder / "home_assistant.template.jsonc"
        token = secrets.token_urlsafe(32)
        secret = secrets.token_urlsafe(16)
        with patch.object(devices, "read_entities", return_value=SWITCHES):
            await room.devices.find_switches({"origin": ORIGIN, "token": token}, WIFI)
            await room.devices.assign(
                {"origin": ORIGIN, "switches": {"sub_a": "switch.a", "sub_b": "switch.b"}}
            )
        self.assertIn("switch.a", account.read_text())
        self.assertNotIn("switch.a", template.read_text())
        self.assertNotIn(token, account.read_text())
        account.write_text(account.read_text().replace("switch.a", "switch.other"))
        (folder / "wifi_password_entry.json").write_text(
            json.dumps({"version": 1, "wifi": {"ssid": "home", "password": secret}})
        )
        replacement = secrets.token_urlsafe(32)
        (folder / "home_assistant_token_entry.json").write_text(
            json.dumps({"version": 1, "token": replacement})
        )
        for name in FORMS:
            (folder / name).chmod(stat.S_IREAD)
        boot = app.Room(Profile(self.path))
        self.assertIsNotNone(boot.dial, boot.settings_error)
        saved = boot.profile.data["home_assistant"]
        self.assertEqual(saved["switches"]["sub_a"]["entity_id"], "switch.other")
        self.assertEqual(unseal(saved["token"], "ha/" + ORIGIN), replacement)
        self.assertEqual(unseal(boot.profile.data["wifi_password"], "wifi/home"), secret)
        for name, blank in FORMS.items():
            self.assertEqual((folder / name).read_bytes(), blank.read_bytes())
            self.assertTrue((folder / name).stat().st_mode & stat.S_IWRITE)
        for text in (secret, token, replacement):
            self.assertNotIn(text, boot.profile.file.read_text())
            self.assertTrue(all(text not in p.read_text() for p in folder.rglob("*") if p.is_file()))
        boot.profile.set("home_assistant", {})
        self.assertNotIn(ORIGIN, account.read_text())
        self.assertNotIn("switch.other", account.read_text())

    async def test_optional_virtual_storage(self):
        room = app.Room(self.profile, enable_simulator=True)
        await room.runner.setup()
        self.addAsyncCleanup(room.runner.cleanup)
        await web.TCPSite(room.runner, "127.0.0.1", 0).start()
        host = f"127.0.0.1:{room.runner.addresses[0][1]}"
        url = "http://" + host
        headers = {"Origin": url, "X-Puck": "1"}
        async with aiohttp.ClientSession(
            url, headers=headers, cookie_jar=aiohttp.CookieJar(unsafe=True)
        ) as client:
            with patch.multiple(portal, LOCAL=host, LOCAL_URL=url):
                ready = await client.get("/api/ready")
                self.assertEqual(await ready.json(), {"id": portal.revision(room.portal.ticket.encode())})
                self.assertEqual((await client.get("/api/state")).status, 401)
                self.assertEqual(
                    (await client.post("/api/login", json={"ticket": room.portal.ticket})).status, 200
                )
                self.assertEqual((await client.get("/api/state", headers={"Host": "other.test"})).status, 403)
                bad = await client.post("/api/quit", json={}, headers={"Origin": "https://other.test"})
                self.assertEqual(bad.status, 403)
                self.assertEqual((await client.get("/api/observed")).status, 409)
                self.profile.set("denon", {"host": "192.168.1.10", "model": "AVR-X3900H"})
                with (
                    patch.object(app, "wifi_now", return_value=WIFI),
                    patch.object(devices, "receiver", return_value={"on": False}),
                ):
                    started = await client.post("/api/watch", json={"active": True})
                    self.assertTrue((await started.json())["watch"]["active"])
                    stopped = await client.post("/api/watch", json={"active": False})
                    self.assertFalse((await stopped.json())["watch"]["active"])
                etag = (await client.get("/api/boot")).headers["ETag"]
                data = secrets.token_bytes(NVS_SIZE)

                async def update(body):
                    result = await client.post("/api/save", data=body, headers={"If-Match": etag})
                    return result.status

                self.assertEqual(await update(b"short"), 400)
                self.assertEqual(await update(data), 200)
                self.assertEqual(await update(data), 409)
                self.assertEqual(Profile(self.path).load_nvs(), data)
