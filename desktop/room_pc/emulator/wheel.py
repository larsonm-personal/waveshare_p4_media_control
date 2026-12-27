"""Connect the persistent USB files and equipment transport to one real P4 runtime."""

import asyncio
import json
import re
import secrets
import time
from collections import deque

from ..errors import Problem, RemoteChanged, SettingsError
from ..storage import handsets
from ..storage.remote_partition import RemotePartition
from ..storage.remote_views import RemoteViews
from ..storage.usb_files import UsbFiles
from .p4 import Puck
from .scene_history import SceneHistory


def feedback(channel, delivery):
    if delivery == "changed":
        return "Remote changed"
    if delivery in ("sent", "confirmed"):
        return channel + " " + delivery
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
    if form.get("page") in ("home", "favorites", "keypad", "settings", "scenes", "shortcuts", "pairing"):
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
        self.views = RemoteViews(profile.directory)
        self.partition = RemotePartition(profile.directory)
        choices = self.settings.get("remotes", {})
        try:
            handsets.publish_profiles(self.handsets)
            artwork = self.prepare_remotes(choices)
        except (SettingsError, OSError):
            artwork = self.partition.recover(choices)
            self.remote_error = (
                "Using the last working remotes. " if artwork else "Full remotes unavailable. "
            ) + "Check the files in remotes/ or restore the affected handset in Remote layouts."
        else:
            self.remember_remotes(artwork)
        self.board = Puck(artwork)
        self.lock = asyncio.Lock()
        self.current = None
        self.input_version = None
        self.page = "home"
        self.panel_role = None
        self.network = {}
        self.row = 0
        self.menu = None
        self.pair_request = None
        self.output = deque(maxlen=32)
        self.check_at = None
        self.recheck = None
        self.scene = None
        self.history = SceneHistory()
        self.last_scene_run = None
        self.displayed_controls = None
        self.displayed_cast = None
        self.scene_frames = set()
        self.watch_revision = 0
        # A reassignment can leave every public reading unchanged.
        self.link_revision = time.monotonic_ns()
        self.notice_until = None

    def remember_remotes(self, artwork):
        self.remote_error = ""
        try:
            self.partition.install(self.settings.get("remotes", {}), artwork)
        except OSError:
            self.remote_error = (
                "Could not save the remote recovery copy. Check free space and reload settings."
            )

    def prepare_remotes(self, choices, restore=()):
        return handsets.prepare(self.handsets, choices, restore)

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

    def watch_started(self):
        # Identical readings can recreate the pre-outage screen. Invalidate
        # its taps without resetting the page or the firmware's Retry action.
        self.watch_revision += 1
        self.scene_frames.clear()

    def control_state(self, readings):
        snapshot = [
            self.watch_revision,
            self.settings,
            self.page,
            self.row,
            self.menu,
            self.scene,
            # Cast time changes only the readout. A seek must not invalidate a
            # volume turn or touch. The actual route and app remain versioned.
            {key: value for key, value in readings.items() if key != "cast"},
            self.notice_until,
            handsets.revision(self),
            self.network if self.page == "network" else None,
        ]
        return json.dumps(snapshot, sort_keys=True)

    def controls_current(self, readings):
        return self.current is not None and self.displayed_controls == self.control_state(readings)

    def picker_touch(self, event):
        gesture = event.get("gesture", event.get("physical", ""))
        return self.page == "scenes" and gesture.startswith("touch ")

    async def prepare_input(self, version, event, readings):
        if not self.current or not isinstance(version, str):
            return False
        if version == self.current["version"] and self.controls_current(readings):
            return True
        # The picker keeps the same touch targets as its progress changes.
        # Volume turns and all other controls still require the exact frame.
        if not self.picker_touch(event) or version not in self.scene_frames or not self.board.running:
            return False
        # Finish refreshing the picker before the P4 hit-tests a tap.
        await self.sync(readings)
        return version in self.scene_frames

    def remember_view(self, role, view):
        try:
            self.views.remember(role, self.settings["remotes"][role], view)
        except OSError:
            self.output.append("Could not save the remote view. Keeping it for this session.")

    async def set_view(self, role, view, readings):
        # Webmin moves the open handset only. Never switch pages to save a position.
        self.remember_view(role, view)
        if self.current and self.panel_role == role and self.board.running:
            request = {"remote_views": {role: view}, "readings": readings}
            self.publish(await self.board.request(request), readings)
        elif self.current:
            self.current["handsets"]["views"][role] = view

    def publish(self, result, readings):
        previous_run = self.pending_scene
        self.page, self.row = result["page"], result["row"]
        self.panel_role = result.get("panel_role")
        # Changing a draft or its cursor can leave the page and scroll position unchanged.
        self.menu = (
            [result["revision"], result["commands"]]
            if self.page in ("shortcuts", "choices", "pairing")
            else None
        )
        if self.panel_role:
            # Include the role, transform and overlay in the displayed input version.
            self.menu = result["commands"]
            if "remote_view" in result:
                self.remember_view(self.panel_role, result["remote_view"])
        self.output.extend(result.get("output", []))
        now = time.monotonic()
        self.history.observe(self.scene, result)
        self.scene = result.get("scene")
        # The Cast reader stays bound to one scene run even after Cancel.
        if self.scene:
            self.last_scene_run = self.scene["run"]
        self.recheck = result.get("recheck")
        self.check_at = now + result["check_ms"] / 1000 if "check_ms" in result else None
        self.notice_until = now + result["notice_ms"] / 1000 if "notice_ms" in result else None

        # A handheld can switch away and back to identical readings. Reuse
        # the input version only while the same controls stay on screen.
        controls = self.control_state(readings)
        unchanged = self.current and self.displayed_controls == controls
        version = self.current["version"] if unchanged else secrets.token_hex(16)
        self.displayed_controls = controls
        self.current = {
            "commands": result["commands"],
            "output": list(self.output),
            "page": self.page,
            "scene": self.scene,
            "hasSceneHistory": bool(self.history.events),
            "navigation": result["navigation"],
            "navigationKeys": result.get("navigation_keys", []),
            "castReady": result.get("cast_ready", False),
            "follow": result["follow"],
            "shortcuts": bool(self.settings["pages"].get("shortcuts")),
            "board": result["board"],
            "version": version,
            "handsets": {
                "roles": list(self.settings["remotes"]) if self.board.remotes else [],
                "revision": handsets.revision(self),
                "views": self.views.selected(self.settings["remotes"]) if self.board.remotes else {},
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
        if not expired and self.displayed_cast == readings.get("cast") and self.controls_current(readings):
            return
        request = {"readings": readings}
        if self.page == "network":
            request["network"] = self.network
        if self.current is None:
            request["wheel"] = self.settings
        self.publish(await self.board.request(request), readings)
        self.displayed_cast = readings.get("cast")

    async def frame(self, readings):
        async with self.lock:
            await self.sync(readings)
            return self.current

    async def panel(self):
        # Reading pixels uses the serial port without making the controls busy.
        return await self.board.request({"panel": True})

    async def apply(self, readings, event, dispatch, handset_senders=None):
        """One input to the P4, at most one matching command to an adapter."""
        if self.page == "settings":
            event = {**event, "network": self.network}
        if self.page in ("handsets", "home", "favorites") or "shortcut" in event:
            # Only firmware knows which role a tile, direct launcher or shortcut will open.
            event = {**event, "remote_views": self.current["handsets"]["views"]}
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
        handset = result.get("handset_press")
        if "action" not in result:
            if handset:
                return result.get("feedback", "No command")
            return "Check the volume limit and receiver state." if result.get("stop_turns") else message
        action = result["action"]
        if handset:
            if not handset_senders or handset not in handset_senders:
                raise RemoteChanged
            dispatch = handset_senders[handset]
        if action["device"] == "denon":
            if action["key"] in ("volume", "mute"):
                return await self.level(readings, action, dispatch, handset=handset)
            if action["key"] == "compression":
                return await self.compression(readings, action, dispatch, handset=handset)
        if handset:
            return await self.press_handset(action, readings, dispatch)
        if action.get("routed"):
            # Complete this press under the dial lock, before a new route can be displayed.
            try:
                message = await dispatch(action, readings)
            except Problem as error:
                self.publish(await self.board.request({"player_result": str(error)}), readings)
                raise
            # An emitter can accept the command and lose the reply. Report
            # uncertainty to both displays without submitting a second key.
            delivery = message["delivery"] if isinstance(message, dict) else "sent"
            self.publish(await self.board.request({"player_result": delivery}), readings)
            return feedback("IR", delivery) if isinstance(message, dict) else message
        if action["device"] == "home_assistant" and action["key"] != "activate_scene":
            return await self.accessory(readings, action, dispatch)
        return await dispatch(action, readings)

    async def compression(self, readings, action, dispatch, *, handset):
        try:
            report = await dispatch(action, readings)
            delivery = report["delivery"]
        except (Problem, TimeoutError, OSError) as error:
            # No trustworthy receipt or readback. Stop the goal on the board.
            report = {"delivery": "blocked", "readings": {}}
            delivery = "changed" if isinstance(error, RemoteChanged) else "uncertain"
        if handset:
            report["handset_result"] = feedback("API", delivery)
        response = await self.board.request(report)
        self.publish(response, report["readings"])
        if handset:
            return response["feedback"]
        if report["delivery"] == "blocked":
            return "Compression stopped. Check the receiver and its input."
        return "Checking compression." if self.check_at else "See the equipment log for the result."

    async def press_handset(self, action, readings, dispatch):
        channel = "IR" if action["key"] == "infrared" else "API"
        try:
            receipt = await dispatch(action, readings)
            # LG and Android TV return after a single submission. The receiver
            # and Home Assistant can also report a lost reply.
            delivery = receipt["delivery"] if isinstance(receipt, dict) else "sent"
        except RemoteChanged:
            delivery = "changed"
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
                delivery = report["level_result"]
            except RemoteChanged:
                # The target check stopped dispatch before a write was attempted.
                report = {"level_result": "blocked", "readings": {}}
                delivery = "changed"
            except (Problem, TimeoutError, OSError):
                report = {"level_result": "offline", "readings": {}}
                delivery = "offline"
            if handset and not message:
                message = feedback("API", delivery)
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
