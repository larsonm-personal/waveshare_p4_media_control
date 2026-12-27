"""Connect the persistent USB files and equipment transport to one real P4 runtime."""

import asyncio
import hashlib
import json
import re
import time
from collections import deque

from ..errors import Problem, SettingsError
from ..storage import handsets
from ..storage.usb_files import UsbFiles
from .p4 import Puck


def feedback(channel, delivery):
    if delivery == "sent":
        return channel + " sent"
    if delivery in ("uncertain", "offline"):
        return channel + " uncertain"
    return "Already set" if delivery == "unchanged" else channel + " unavailable"


def input_event(form, local):
    """Only typed controls can reach the board, never arbitrary serial data."""
    if "handset" in form:
        if form["handset"] not in ("receiver", "tv", "disc", "shield") or not all(
            type(form.get(n)) in (int, float) and 0 <= form[n] <= 65535 for n in ("x", "y")
        ):
            raise SettingsError("Invalid remote tap.")
        return {n: form[n] for n in ("handset", "x", "y")}
    if isinstance(form.get("guide"), bool):
        return {"guide": form["guide"]}
    if form.get("page") in ("home", "keypad", "settings", "scenes", "shortcuts", "pairing"):
        return {"page": form["page"]}
    if form.get("remote") in ("tv", "shield") and form.get("key") in (
        "up",
        "down",
        "left",
        "right",
        "back",
        "select",
        "home",
        "toggle",
    ):
        return {"remote": form["remote"], "key": form["key"]}
    if "modifier" in form or "shift" in form:
        usage = form.get("usage")
        modifier = form.get("modifier")
        shift = form.get("shift")
        if (
            type(usage) is not int
            or not 4 <= usage <= 0x65
            or modifier not in ("ctrl", "alt")
            or not isinstance(shift, bool)
        ):
            raise SettingsError("Invalid keyboard shortcut.")
        return {"shortcut": {"usage": usage, "ctrl": modifier == "ctrl", "shift": shift}}
    if type(form.get("usage")) is int and form["usage"] in (0x28, 0x29, 0x4A, 0x4F, 0x50, 0x51, 0x52, 0x58):
        return {"usage": form["usage"]}
    if isinstance(form.get("follow"), bool):
        return {"follow": form["follow"]}
    gesture = form.get("gesture")
    if not isinstance(gesture, str) or len(gesture) > 64:
        raise SettingsError("Invalid gesture.")
    turn = re.fullmatch(r"turn -?[1-6]", gesture)
    touch = re.fullmatch(r"touch(?: [0-9]{1,3}){4}", gesture) and all(
        int(n) < 466 for n in gesture.split()[1:]
    )
    if not (turn or touch):
        raise SettingsError("Invalid gesture.")
    return {"physical" if local else "gesture": gesture}


class LiveDial:
    def __init__(self, profile):
        self.drive = UsbFiles(profile)
        self.handsets = self.drive.directory / "remotes"
        self.remote_error = ""
        try:
            handsets.publish_profiles(self.handsets)
            artwork = self.prepare_remotes(self.settings.get("remotes", {}))
        except (SettingsError, OSError):
            # A damaged private handset must not disable the normal dial.
            self.remote_error = (
                "Check the selected profiles and artwork in remotes/ or choose another handset."
            )
            artwork = b""
        self.board = Puck(artwork)
        self.lock = asyncio.Lock()
        self.current = None
        self.input_version = None
        self.page = "home"
        self.network = {}
        self.row = 0
        self.menu = None
        self.pair_request = None
        self.output = deque(maxlen=32)
        self.check_at = None
        self.recheck = None
        self.scene = None
        self.scene_frames = set()
        # A reassignment can leave every public reading unchanged.
        self.link_revision = time.monotonic_ns()
        self.notice_until = None

    def prepare_remotes(self, choices):
        return handsets.prepare(self.handsets, choices)

    @property
    def settings(self):
        return self.drive.settings

    @property
    def check_device(self):
        return self.recheck["device"] if self.recheck else "denon"

    @property
    def pending_scene(self):
        if self.current and self.scene and self.scene["state"] == "pending":
            return self.scene["run"]
        return None

    def links_changed(self):
        self.link_revision += 1
        self.current = self.check_at = None

    def version(self, readings):
        snapshot = [
            self.settings,
            self.page,
            self.row,
            self.menu,
            self.scene,
            readings,
            self.notice_until,
            self.link_revision,
            self.network if self.page == "network" else None,
        ]
        return hashlib.sha256(json.dumps(snapshot, sort_keys=True).encode()).hexdigest()

    def picker_touch(self, event):
        gesture = event.get("gesture", event.get("physical", ""))
        return self.page == "scenes" and gesture.startswith("touch ")

    async def prepare_input(self, version, event, readings):
        if not self.current or not isinstance(version, str):
            return False
        if version == self.current["version"] and version == self.version(readings):
            return True
        # The picker keeps the same touch targets as its progress changes.
        # Volume turns and all other controls still require the exact frame.
        if not self.picker_touch(event) or version not in self.scene_frames or not self.board.running:
            return False
        # Finish refreshing the picker before the P4 hit-tests a tap.
        await self.sync(readings)
        return version in self.scene_frames

    def publish(self, result, readings):
        previous_run = self.pending_scene
        self.page, self.row = result["page"], result["row"]
        # Changing a draft or its cursor can leave the page and scroll position unchanged.
        self.menu = (
            [result["revision"], result["commands"]]
            if self.page in ("shortcuts", "choices", "pairing")
            else None
        )
        self.output.extend(result.get("output", []))
        now = time.monotonic()
        self.scene = result.get("scene")
        self.recheck = result.get("recheck")
        self.check_at = now + result["check_ms"] / 1000 if "check_ms" in result else None
        self.notice_until = now + result["notice_ms"] / 1000 if "notice_ms" in result else None
        self.current = {
            "commands": result["commands"],
            "output": list(self.output),
            "page": self.page,
            "scene": self.scene,
            "navigation": result["navigation"],
            "follow": result["follow"],
            "shortcuts": bool(self.settings["pages"].get("shortcuts")),
            "board": result["board"],
            "version": self.version(readings),
            "handsets": {
                "roles": list(self.settings["remotes"]) if self.board.remotes else [],
                "revision": handsets.revision(self),
            },
            "colors": self.settings["display"].get("theme", {}).get("colors", {}),
        }

        # Never reinterpret an old Cancel tap as All off, Retry or a new scene's Cancel.
        if self.page != "scenes" or self.pending_scene != previous_run:
            self.scene_frames.clear()
        if self.page == "scenes" and self.pending_scene:
            self.scene_frames.add(self.current["version"])
        self.input_version = None if result.get("stop_turns") else self.current["version"]

    async def sync(self, readings):
        if not self.board.running:
            self.current = None
        expired = self.notice_until and time.monotonic() >= self.notice_until
        if self.current and not expired and self.current["version"] == self.version(readings):
            return
        request = {"readings": readings}
        if self.page == "network":
            request["network"] = self.network
        if self.current is None:
            request["wheel"] = self.settings
        self.publish(await self.board.request(request), readings)

    async def frame(self, readings):
        async with self.lock:
            await self.sync(readings)
            return self.current

    async def panel(self):
        # Reading pixels uses the serial port without making the controls busy.
        return await self.board.request({"panel": True})

    async def apply(self, readings, event, dispatch):
        """One input to the P4, at most one matching command to an adapter."""
        if self.page == "settings":
            event = {**event, "network": self.network}
        result = await self.board.request(event)
        self.pair_request = result.get("pair")
        message = ""
        try:
            if "display" in result:
                display = {**self.settings["display"], **result["display"]}
                self.drive.write("display", display)
                message = "Display settings saved."
            if "shortcuts" in result:
                self.drive.write("pages", {**self.settings["pages"], "shortcuts": result["shortcuts"]})
                message = "Shortcuts saved to pages/shortcuts.jsonc."
            if "follow" in event:
                pages = self.settings["pages"]
                keyboard = "follow player" if result["follow"] else "off"
                keypad = {**pages["keypad"], "keyboard": keyboard}
                self.drive.write("pages", {**pages, "keypad": keypad})
                message = "Keyboard navigation saved."
        except (SettingsError, OSError):
            # Restore the last accepted configuration on the next frame.
            self.current = None
            raise
        self.publish(result, readings)
        if "handset" in event:
            if "action" not in result:
                return result.get("feedback", "No command")
            return await self.press_handset(result["action"], readings, dispatch)
        if "action" not in result:
            return "Check the volume limit and receiver state." if result.get("stop_turns") else message
        action = result["action"]
        if action.get("routed"):
            # Complete this press under the dial lock, before a new route can be displayed.
            try:
                message = await dispatch(action, readings)
            except Problem as error:
                self.publish(await self.board.request({"player_result": str(error)}), readings)
                raise
            self.publish(await self.board.request({"player_result": "sent"}), readings)
            return message
        if action["device"] == "denon" and action["key"] in ("volume", "mute"):
            return await self.level(readings, action, dispatch)
        if action["device"] == "home_assistant" and action["key"] != "activate_scene":
            return await self.accessory(readings, action, dispatch)
        if action["key"] != "compression":
            return await dispatch(action, readings)

        try:
            report = await dispatch(action, readings)
        except (Problem, TimeoutError, OSError):
            # No trustworthy receipt or readback. Stop the goal on the board.
            report = {"delivery": "blocked", "readings": {}}
        response = await self.board.request(report)
        self.publish(response, report["readings"])
        if report["delivery"] == "blocked":
            return "Compression stopped. Check the receiver and its input."
        return "Checking compression." if self.check_at else "See the equipment log for the result."

    async def press_handset(self, action, readings, dispatch):
        if action["device"] == "denon" and action["key"] in ("volume", "mute"):
            return await self.level(readings, action, dispatch, handset=True)
        channel = "IR" if action["key"] == "infrared" else "API"
        try:
            receipt = await dispatch(action, readings)
            # LG and Android TV return after a single submission. The receiver
            # and Home Assistant can also report a lost reply.
            delivery = receipt["delivery"] if isinstance(receipt, dict) else "sent"
        except Problem:
            delivery = "blocked"
        except (TimeoutError, OSError):
            delivery = "uncertain"
        message = feedback(channel, delivery)
        self.publish(await self.board.request({"handset_result": message}), readings)
        return message

    async def level(self, readings, action, dispatch, *, handset=False):
        # One absolute write. Only the firmware can request another main-zone read.
        message = ""
        while True:
            try:
                report = await dispatch(action, readings)
            except (Problem, TimeoutError, OSError):
                report = {"level_result": "offline", "readings": {}}
            if handset and not message:
                message = feedback("API", report["level_result"])
                report["handset_result"] = message
            readings = report["readings"]
            result = await self.board.request(report)
            self.publish(result, readings)
            action = result.get("action", {})
            if action.get("device") != "denon" or action.get("key") != "level_read":
                return message or ("Check the equipment log." if result.get("stop_turns") else "")

    async def accessory(self, readings, action, dispatch):
        # A fresh, targeted read can authorize one write. Never replay a write
        # because a response went missing or because a frame was refreshed.
        for key in ("check", "switch"):
            if action.get("device") != "home_assistant" or action.get("key") != key:
                break
            try:
                report = await dispatch(action, readings)
            except (Problem, TimeoutError, OSError):
                report = {"accessory": "blocked", "readings": {}}
            readings = report["readings"]
            response = await self.board.request(report)
            self.publish(response, readings)
            action = response.get("action", {})
        return "Checking accessory." if self.check_at else "See the equipment log for the result."
