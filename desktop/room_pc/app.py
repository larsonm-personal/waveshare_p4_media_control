"""Coordinate the live P4, equipment and room settings behind Webmin."""

import asyncio
import contextlib
import hmac
import json
import os
import time
from functools import partial

from aiohttp import web

from .addresses import address
from .emulator import denon_review
from .emulator.wheel import LiveDial, input_event
from .equipment import controls, denon, discovery, enrollment, heos
from .equipment.devices import Equipment
from .equipment.dial_pairing import DialPairing
from .equipment.handsets import api_keys, handset_sender, infrared, ir_catalog, tv_inputs
from .equipment.monitor import RoomWatch
from .equipment.recording import DenonRecording
from .equipment.scenes import drive_scene
from .errors import Problem, SettingsError
from .network import Lan, WifiProbe, wifi_now
from .paths import SIM
from .portal import COOKIE, Portal, failure
from .storage import handsets
from .storage.profile import Profile
from .storage.remote_views import valid_view


class Room:
    def __init__(self, profile, *, enable_simulator=False, load=True, listener=None):
        self.enable_simulator = enable_simulator
        self.profile = profile
        self.devices = Equipment(profile)
        self.dial = None
        self.settings_error = ""
        if load:
            self.load_settings()
        self.pairings = enrollment.Pairings(self.devices)
        self.dial_pairing = DialPairing(self)
        self.lan = Lan(profile, on_revoke=self.revoke_pairing)
        self.portal = Portal(self.lan, profile)
        self.wifi_checked = 0
        self.stop = asyncio.Event()
        self.monitor = RoomWatch(self.devices)
        self.review_lock = asyncio.Lock()
        self.retry_task = None
        self.retry_link = None
        self.lighting_task = None
        self.scene_task = None
        self.scene_write = None
        self.runner = self.portal.runner(self.api, self.close_watch, simulator=enable_simulator)
        self.listener = listener or self.runner
        self.code_update = ""

    def load_settings(self):
        try:
            self.dial = LiveDial(self.profile)
        except (SettingsError, Problem) as error:
            self.settings_error = str(error)
        except (KeyError, TypeError, AttributeError, ValueError, OSError, TimeoutError):
            self.settings_error = "Check the files in pc_usb and the puck_usb build, then reload settings."

    def revoke_pairing(self, owner=None):
        self.pairings.clear(owner)
        if owner is None or owner == self.dial_pairing.owner:
            self.dial_pairing.cancel()

    async def close_watch(self, _app):
        self.revoke_pairing()
        for task in (self.retry_task, self.lighting_task, self.scene_task, self.scene_write):
            if task:
                task.cancel()
                await asyncio.gather(task, return_exceptions=True)
        await self.monitor.stop()
        if self.dial:
            await self.dial.board.close()

    async def wifi(self):
        current = await wifi_now()
        configured = self.profile.data.get("wifi")
        if configured and current.ssid != configured:
            raise Problem("Reconnect to your saved home Wi-Fi to use the room.")
        return current

    def remember_wifi(self, wifi):
        if not self.profile.data.get("wifi"):
            self.profile.set("wifi", wifi.ssid)

    def state(self, local):
        readings = self.devices.readings()
        data = {
            "local": local,
            "codeUpdate": self.code_update,
            "readings": readings,
            "watch": self.monitor.status(),
            "cast": {"active": bool(self.devices.cast.task), "message": self.devices.cast.message},
            "checked": {k: v.checked for k, v in self.devices.last.items()},
        }
        if self.enable_simulator:
            data.update(
                canCopy=bool(self.devices.observed(readings)),
                sim=SIM.exists(),
                saved=self.profile.nvs.exists(),
            )
        if local:
            data.update(profile=self.profile.public(), share=self.lan.status())
        return data

    async def live_state(self, local, message="", owner=None, *, input_version=None, setup_device=None):
        data = self.state(local)
        if self.monitor.recording:
            data["denonRecording"] = self.monitor.recording.status(owner)
        if self.dial:
            try:
                data["dial"] = await self.dial.frame(data["readings"])
                # Only this gesture's own frame can release queued knob movement.
                if input_version and input_version == data["dial"]["version"]:
                    data["inputVersion"] = input_version
            except (SettingsError, OSError) as error:
                data["dialError"] = (
                    str(error) if isinstance(error, SettingsError) else "Could not start the emulated puck."
                )
        else:
            data["dialError"] = self.settings_error
        # A pairing grant can be revoked while the emulator draws a frame.
        data["connected"] = {name: bool(self.profile.data.get(name)) for name in self.devices.locks}
        data["message"] = message
        data["pairing"] = bool(self.lan.pairing_owner and (local or self.lan.pairing_owner == owner))
        if local or data["pairing"]:
            if setup_device:
                data["setupDevice"] = setup_device
            data["roles"] = self.profile.roles
            data["pairingSeconds"] = enrollment.SECONDS
            data["savedAddresses"] = self.devices.saved_addresses()
            data["volumeLimit"] = self.volume_limit()
            if self.dial and self.dial.remote_error:
                data["remoteError"] = self.dial.remote_error
        return web.json_response(data)

    def active_wifi(self):
        # The watch samples the station every three seconds. Allow one missed check.
        if time.monotonic() - self.wifi_checked > 6:
            return None
        return self.monitor.wifi

    def cast_route(self):
        # Let the P4 identify the player. Bind the optional reader to the same
        # physical subscriptions and observed inputs for the whole watch.
        dial = self.dial
        devices = self.devices
        wifi = self.active_wifi()
        if (
            not wifi
            or not dial
            or not dial.current
            or not dial.current.get("castReady")
            or not devices.shield
        ):
            return None
        seen = devices.device_readings()
        zone = seen.get("denon", {})
        shield = seen.get("shield", {})
        tv = seen.get("tv", {})
        if (
            not zone.get("on")
            or not zone.get("input")
            or not shield.get("on")
            or not shield.get("app_id")
            or shield.get("revision") != devices.shield.revision
            or seen.get("expired_inputs")
            or devices.pairing.pending
        ):
            return None
        return (
            wifi,
            dial.watch_revision,
            dial.last_scene_run,
            zone["input"],
            devices.shield,
            devices.shield.revision,
            devices.tv,
            tv.get("on"),
            tv.get("input_id"),
            tv.get("app_id"),
        )

    async def watch_cast(self, form, local, owner):
        watch = self.devices.cast
        if form == {"action": "stop"}:
            watch.stop()
        elif form == {"action": "start"}:
            record = self.profile.data.get("shield")
            wifi = self.active_wifi()
            if (
                not wifi
                or not self.devices.linked("shield", record)
                or not self.dial
                or not self.dial.controls_current(self.devices.device_readings())
                or not self.dial.current.get("castReady")
            ):
                return failure("Select the paired Shield and wait for a current app and receiver input.", 409)
            watch.start(address(record["host"], wifi.network), self.cast_route)
        else:
            return failure("Choose Start or Stop for Cast.")
        return await self.live_state(local, owner=owner)

    async def start_live(self, manual=False):
        if not self.dial:
            return
        if not any(self.profile.data.get(k) for k in self.devices.locks):
            return
        if manual:
            self.devices.blocked.clear()
        try:
            wifi = await self.wifi()
        except Problem as error:
            self.devices.last.clear()
            self.monitor.message = str(error)
            return
        self.wifi_checked = time.monotonic()
        if self.monitor.start(wifi, continuous=True):
            self.dial.watch_started()

    async def reload_settings(self):
        # Validate the entire candidate before disturbing the running room.
        if self.dial and self.dial.lock.locked():
            raise Problem("Wait for the dial to finish, then reload.")
        candidate = Profile(self.profile.directory, self.profile.usb)
        if candidate.data.get("wifi") != self.profile.data.get("wifi"):
            raise Problem("Quit and reopen Media Puck to change the saved Wi-Fi.")
        for name in self.devices.locks:
            if not isinstance(candidate.data.get(name, {}), dict):
                raise Problem("Check the device entries in room.local.json.")
        dial = LiveDial(candidate)
        if dial.remote_error and self.dial and self.dial.board.remotes:
            raise SettingsError(dial.remote_error)
        # Only a change to the separate flash image needs a new emulated boot.
        if self.scene_task:
            self.scene_task.cancel()
        if self.retry_task:
            self.retry_task.cancel()
            self.retry_task = None
        if self.lighting_task:
            self.lighting_task.cancel()
        if self.dial:
            if self.dial.board.remotes == dial.board.remotes:
                dial.board = self.dial.board
            else:
                await self.dial.board.close()
            dial.lock = self.dial.lock
        self.revoke_pairing()
        await self.monitor.stop()
        self.devices.last.clear()
        self.profile.data, self.profile.roles = candidate.data, candidate.roles
        self.profile.drive = candidate.drive
        self.dial = dial
        await self.start_live(manual=True)

    async def remote_position(self, form, owner):
        dial = self.dial
        role = form.get("role")
        if not isinstance(role, str) or not valid_view(form.get("view")):
            return failure("Invalid remote view.")
        if not dial or not dial.board.remotes:
            return failure("Choose a handset in Remote layouts first.")
        async with dial.lock:
            if (
                dial is not self.dial
                or role not in dial.settings["remotes"]
                or form.get("revision") != handsets.revision(dial)
            ):
                return failure("Remote changed. Reopen Full remotes.", 409)
            await dial.set_view(role, form["view"], self.devices.readings())
        return await self.live_state(owner is None, owner=owner)

    async def remote_settings(self, form, owner):
        self.check_pairing_access(owner)
        dial = self.dial
        if not dial or dial.lock.locked():
            return failure("Wait for the dial to be ready.", 409)
        previous = handsets.selection(dial.settings)
        if not form:
            menu = handsets.menu(dial.handsets, previous)
            menu["tv_inputs"] = tv_inputs(self.devices)
            return web.json_response(menu)
        if set(form) - {"restore"} != {"previous", "selected"} or form["previous"] != previous:
            return failure("The remote selections changed. Reopen the editor and try again.", 409)
        if dial.pending_scene or dial.recheck:
            return failure("Wait for the room change to finish.", 409)
        async with dial.lock:
            selected = form["selected"]
            if not isinstance(selected, dict) or set(selected) != set(previous):
                return failure("Choose the remote layouts and button size.")
            choices = selected["remotes"]
            if not isinstance(choices, dict):
                return failure("Choose a profile for each remote or leave it off.")
            restore = form.get("restore", {})
            if not isinstance(restore, dict):
                return failure("Choose the handsets to restore.")
            # Keypad commands and zoom settings live outside the artwork partition.
            previous_artwork = dial.board.remotes
            repack = choices != previous["remotes"] or bool(restore)
            artwork = dial.prepare_remotes(choices, restore) if repack else previous_artwork
            with handsets.restore_files(dial.handsets, choices, restore):
                dial.drive.write_remotes(selected)
            if repack:
                dial.remember_remotes(artwork)
            if artwork != previous_artwork:
                await dial.board.close()
                dial.board.remotes = artwork
            if artwork != previous_artwork or previous != selected:
                dial.links_changed()
        return await self.live_state(owner is None, owner=owner)

    def volume_limit(self):
        receiver = self.profile.data.get("denon")
        if self.dial and receiver and receiver.get("model"):
            return {
                "host": receiver["host"],
                "model": receiver["model"],
                "db": self.dial.settings["volume_ceiling_db"],
            }
        return None

    async def set_volume_limit(self, form, owner):
        self.check_pairing_access(owner)
        dial = self.dial
        if not dial or dial.lock.locked():
            return failure("Wait for the dial to be ready.", 409)
        current = self.volume_limit()
        if not current or form.get("previous") != current:
            return failure("The receiver or limit changed. Review the saved limit and try again.", 409)
        if set(form) != {"previous", "db"}:
            return failure("Choose a maximum level or turn off volume control.")
        # The same firmware parser checks numeric type, range and half dB steps on USB import.
        async with dial.lock:
            dial.drive.write("volume_ceiling_db", form["db"])
            dial.links_changed()
        return await self.live_state(owner is None, owner=owner)

    def button_revision(self):
        # Readings change during editing. Only bind the draft to the saved layout,
        # scene order and device assignments. Do not publish the pairing records.
        settings = self.dial.settings
        assignments = [self.profile.data.get(k) for k in self.devices.locks]
        snapshot = json.dumps(
            [
                settings["pages"],
                settings["scenes"],
                settings.get("properties"),
                settings.get("remotes"),
                handsets.revision(self.dial),
                assignments,
            ],
            sort_keys=True,
        )
        return hmac.digest(self.portal.ticket.encode(), snapshot.encode(), "sha256").hex()

    async def receiver_recording(self, form, owner):
        capture = self.monitor.recording
        if capture and capture.owner != owner:
            return failure("Another session owns this recording.", 409)
        if form in ({"action": "start"}, {"action": "start-heos"}):
            if capture:
                return failure("Discard the previous recording before starting another.", 409)
            wifi = self.active_wifi()
            record = self.profile.data.get("denon")
            if not wifi or not self.devices.linked("denon", record):
                return failure("Connect the Denon and resume room updates first.", 409)
            host = None
            if form["action"] == "start-heos":
                if not heos.PYTHON.is_file():
                    return failure("Set up the optional HEOS reader first.", 409)
                host = address(record["host"], wifi.network)
            capture = self.monitor.recording = DenonRecording(owner, host)
        elif not capture:
            return failure("Start a Denon recording first.", 409)
        elif form == {"action": "discard"}:
            self.monitor.finish_recording(discard=True)
            return web.json_response({})
        elif form == {"action": "finish"}:
            self.monitor.finish_recording()
        elif form in ({"action": "download"}, {"action": "review"}):
            if capture.status(owner)["phase"] != "ready":
                return failure("Finish a recording with at least one active reading first.", 409)
            if self.review_lock.locked():
                return failure("A receiver download is already in progress.", 409)
            async with self.review_lock:
                text = capture.export(await denon.recording(capture.samples))
                if form["action"] == "review":
                    text = await denon_review.offline_review(text)
            if self.monitor.recording is not capture:
                return failure("The recording was discarded.", 409)
            return web.json_response({"text": text})
        else:
            return failure("Choose a Denon recording action.")
        return web.json_response(capture.status(owner))

    async def receiver_check(self, action):
        # Use the same receiver lock as polling and commands. A request carries no host or routes.
        async with self.devices.locks["denon"]:
            dial, wifi = self.dial, self.active_wifi()
            record = self.profile.data.get("denon")
            if not dial or not record:
                return failure("Load settings and connect a Denon receiver first.", 409)
            if not wifi:
                return failure("Resume room updates before checking the Denon.", 409)
            host = address(record["host"], wifi.network)
            if action == "scene-inputs":
                report = await denon.scene_inputs(host, record["model"], dial.drive.routes)
            else:
                report = await denon.audio_report(host, record["model"])
                # Keep comparisons on the same receiver without sharing its address.
                identity = json.dumps(record, sort_keys=True).encode()
                report["session"] = hmac.digest(self.portal.ticket.encode(), identity, "sha256").hex()
            if (
                dial is not self.dial
                or record is not self.profile.data.get("denon")
                or wifi != self.monitor.wifi
            ):
                return failure("The room changed. Check the Denon again.", 409)
            return web.json_response({"checked": int(time.time()), **report})

    async def buttons(self, form=None):
        dial = self.dial
        if not dial:
            return failure("Reload settings to open the dial.", 409)
        async with dial.lock:
            stale = "Buttons or equipment changed. Cancel and reopen Edit buttons."
            if dial is not self.dial:
                return failure(stale, 409)
            version = self.button_revision()
            if form is None:
                request = {name: bool(self.profile.data.get(name)) for name in ("denon", "shield")}
            else:
                if form.get("revision") != version:
                    return failure(stale, 409)
                draft = form.get("draft")
                if (
                    form.get("action") not in ("preview", "apply")
                    or not isinstance(draft, str)
                    or not 0 < len(draft.encode()) <= 16384
                ):
                    return failure("Send a button layout up to 16 KiB.")
                request = {"draft": draft, "preview": form["action"] == "preview"}
                if request["preview"]:
                    request["network"] = dial.network

            await dial.sync(self.devices.readings())
            result = await dial.board.request({"editor": request, "wheel": dial.settings})
            if dial is not self.dial or version != self.button_revision():
                return failure(stale, 409)
            if result is None:
                return failure(
                    "Check the page actions, JSON and Scenes exit. Saved buttons are unchanged.", 422
                )
            if form is None:
                return web.json_response({**result, "revision": version})
            if request["preview"]:
                return web.json_response(result)

            if result != dial.settings["pages"]:
                dial.drive.write("pages", result)
                # Install the validated wheel on the next frame, before any further taps or retries.
                dial.current = dial.check_at = None
            return web.json_response({})

    async def input(self, form, local, owner=None):
        dial = self.dial
        event = input_event(form, local)
        version = form.get("version")
        # Keep this tap on its original connection, even if Wi-Fi returns
        # while the picker is waiting for the dial or the P4 is drawing.
        wifi = self.active_wifi()
        # A picker tap can wait for the current panel read or firmware poll.
        # Recheck the displayed controls after acquiring the dial.
        if not dial or (dial.lock.locked() and not dial.picker_touch(event)):
            return failure("The dial is busy. Try again.", 409)
        async with dial.lock:
            readings = self.devices.readings()
            if dial is not self.dial or not await dial.prepare_input(version, event, readings):
                return failure("The room changed. Try again.", 409)

            if dial.page == "pairing" and not local and "page" not in event:
                if not owner or owner != self.lan.pairing_owner:
                    return failure("Confirm your Webmin password to connect equipment.", 403)
                self.check_pairing_access(owner)
            if (
                "usage" in event or "shortcut" in event or event.get("guide")
            ) and self.devices.pairing.pending:
                return failure("Finish pairing before using the keyboard.", 409)
            roles = dial.settings.get("remotes", {})
            on_panel = dial.panel_role and ("gesture" in event or "physical" in event)
            if "handset" in event or on_panel:
                role = dial.panel_role if on_panel else event["handset"]
                if (
                    (not on_panel and form.get("revision") != handsets.revision(dial))
                    or not dial.board.remotes
                    or role not in roles
                ):
                    return failure("Remote changed. Reopen Full remotes.", 409)
                roles = (role,)
                if on_panel:
                    event["panel_role"] = role
            elif "shortcut" not in event and not (
                dial.page in ("home", "favorites")
                and event.get("gesture", event.get("physical", "")).startswith("touch ")
            ):
                roles = ()

            # Only firmware knows the target of a saved binding. Capture the
            # same pre-press state for each possible target before the exchange.
            dispatch = partial(self.dispatch, wifi)
            senders = {}
            if roles and dial.board.remotes:
                busy = (
                    self.devices.pairing.pending
                    or dial.pending_scene
                    or dial.check_at
                    or (self.scene_write and not self.scene_write.done())
                )
                if not busy:
                    event["api_keys"] = api_keys(self.devices, roles, readings)
                    senders = {role: handset_sender(self.devices, role, dispatch, dial) for role in roles}
                elif "handset" in event:
                    return failure("Wait for the room change to finish.", 409)
                # Local controls still work. No capabilities means no key delivery.
            links = self.profile.data
            previous = dial.pending_scene
            message = await dial.apply(readings, event, dispatch, senders)
            if previous != dial.pending_scene:
                if self.scene_task:
                    self.scene_task.cancel()
                if dial.pending_scene:
                    self.scene_task = asyncio.create_task(drive_scene(self, dial, dial.pending_scene, wifi))
            setup = self.dial_pairing.handle(dial.pair_request, owner) if dial.pair_request else None
            if dial.check_at:
                self.retry_link = (wifi, links.get(dial.check_device))
                if not self.retry_task or self.retry_task.done():
                    self.retry_task = asyncio.create_task(self.check_equipment(dial))
            input_version = dial.input_version
        return await self.live_state(local, message, owner, input_version=input_version, setup_device=setup)

    async def dispatch(self, wifi, action, shown):
        # A link can change while waiting for a device lock or a write reply.
        # Adapters call this again before a follow-up request or publication.
        def require_wifi():
            if not wifi or wifi is not self.active_wifi():
                raise Problem("Refresh the room before using the controls.")
            return wifi

        if action["device"] == "home_assistant" and action["key"] == "activate_scene":
            # The P4 marks lighting busy until it receives the single result.
            self.lighting_task = asyncio.create_task(
                self.activate_lighting(self.dial, self.dial.link_revision, require_wifi, action["target"])
            )
            return "Requested lighting scene."
        if action["device"] == "denon" and action["key"] in controls.LEVEL_KEYS:
            require_wifi()
            # A slow format poll can yield. Never queue motion behind a manual check.
            await self.monitor.cancel_poll("denon")
            if self.devices.locks["denon"].locked():
                raise Problem("The receiver is busy. Try again.")
        if action["device"] == "home_assistant" and action["key"] == "infrared":
            return await infrared(self.devices, require_wifi(), action)
        return await controls.send(self.devices, require_wifi, action, shown)

    async def activate_lighting(self, dial, revision, require_wifi, role):
        if dial is not self.dial or dial.link_revision != revision:
            return
        result = "refused"
        with contextlib.suppress(Problem, ValueError, OSError):
            result = await controls.lighting(self.devices, require_wifi(), role)
        async with dial.lock:
            if (
                dial is self.dial
                and dial.link_revision == revision
                and dial.current
                and dial.board.running
                and self.lighting_task is asyncio.current_task()
            ):
                readings = self.devices.readings()
                try:
                    reply = await dial.board.request({"lighting_result": result, "readings": readings})
                    dial.publish(reply, readings)
                except (SettingsError, OSError):
                    dial.current = None

    async def check_equipment(self, dial):
        """Wake the firmware at its deadline without holding the lock between attempts."""
        while dial is self.dial and dial.check_at:
            await asyncio.sleep(max(0, dial.check_at - time.monotonic()))
            async with dial.lock:
                if dial is not self.dial or not dial.check_at or not dial.board.running:
                    return
                if time.monotonic() < dial.check_at:
                    continue  # A newer tap moved the deadline.
                wifi, record = self.retry_link
                device = dial.check_device
                linked = (
                    wifi is not None and wifi is self.active_wifi() and self.devices.linked(device, record)
                )
                # The last interval is also a read. Late success must win over a timeout.
                if linked and device == "denon":
                    await self.devices.refresh("denon", wifi)
                seen = self.devices.readings() if linked else {}
                event = {"retry": True, "readings": seen}
                if not linked and device == "home_assistant":
                    event["accessory"] = "blocked"
                dispatch = partial(self.dispatch, wifi)
                try:
                    if linked and dial.recheck:
                        await dial.accessory(seen, dial.recheck, dispatch)
                    else:
                        await dial.apply(seen, event, dispatch)
                except SettingsError:
                    return  # Never replay an action on a restarted P4.

    async def enroll(self, action, form, owner, authorize):
        with self.pairings.request(action, form["attempt"], owner, authorize) as check:
            wifi = await self.wifi()
            check()
            if action == "shield-start":
                host = address(form["host"], wifi.network)
                try:
                    await self.devices.pairing.begin(host, wifi, owner, check)
                except Problem:
                    raise
                except Exception:
                    raise Problem("Cannot start pairing. Turn on the Shield and check its address.") from None
                return web.json_response({})
            if action == "switches":
                choices = await self.devices.find_switches(form, wifi, owner, check)
                saved = self.devices.assignments(form["origin"].rstrip("/"))
                lighting = self.profile.drive.lighting if self.profile.drive else {}
                return web.json_response(
                    {
                        "choices": choices,
                        **({"lighting": lighting} if lighting else {}),
                        "accessories": self.profile.drive.accessories if self.profile.drive else [],
                        # A paired browser may keep an offline link without learning a
                        # private ID absent from its own discovery results.
                        "assigned": {
                            role: name if owner is None or name in choices else "keep"
                            for role, name in saved.items()
                        },
                    }
                )
            if action == "check-links":
                states = await self.devices.check_links(form, owner, check)
                return web.json_response({"states": states})
            if action == "assign":
                # Keep a link change outside the read/write/readback of a single tap.
                if self.dial.lock.locked():
                    raise Problem("Wait for the current request before changing links.")
                async with self.dial.lock:
                    await self.devices.assign(form, owner, check)
                    self.dial.links_changed()
            else:
                await self.devices.link(action, form, wifi, owner, check)

        self.remember_wifi(wifi)
        if action in ("tv", "shield"):
            await self.monitor.reconnect(action)
        await self.start_live()
        return await self.live_state(owner is None, owner=owner)

    async def api(self, request):
        action = request.match_info["action"]
        local = not request.secure
        owner = None if local else request.cookies.get(COOKIE)
        if request.method == "GET":
            return await self.read(action, local, owner)
        if request.method != "POST":
            return failure("Use POST.", 405)
        form = await request.json()
        if action == "remote-position":
            return await self.remote_position(form, owner)
        if action == "remote-view":
            if not self.dial or not self.dial.board.remotes:
                return failure("Choose a handset in Remote layouts first.")
            return web.json_response(handsets.view(self.dial))
        if action == "buttons":
            return await self.buttons(form)
        if action == "input":
            return await self.input(form, local, owner)
        if action == "cast":
            return await self.watch_cast(form, local, owner)
        if action == "denon-recording":
            return await self.receiver_recording(form, owner)
        if action in ("scene-inputs", "denon-audio"):
            if form != {}:
                return failure("This check only reads the saved receiver.")
            return await self.receiver_check(action)
        if action == "picture":
            if not isinstance(form, dict) or set(form) != {"group"}:
                return failure("Choose a picture setting group.")
            if not self.active_wifi():
                return failure("Resume room updates before checking the LG.", 409)
            return web.json_response(await self.devices.picture(form["group"]))
        if action == "allow-pairing":
            if not local and form.get("allow") is True and form.get("password"):
                await self.lan.login(form["password"], pairing_for=owner)
            elif form.get("allow") is False and (local or owner == self.lan.pairing_owner):
                self.lan.pairing_owner = None
            else:
                return failure("Confirm your Webmin password to pair equipment.", 403)
            return await self.live_state(local, owner=owner)

        device = enrollment.START.get(action) or enrollment.FOLLOW_UP.get(action)
        pairing = device is not None or action in (
            "discover",
            "denon",
            "volume-limit",
            "remote-settings",
            "ir-destinations",
            "ir-commands",
            "cancel-pairing",
        )
        if not local and not (pairing and owner and owner == self.lan.pairing_owner):
            return failure("This operation needs local access or an active pairing session.", 403)
        if action in ("ir-destinations", "ir-commands"):
            self.check_pairing_access(owner)
            emitter = None
            if action == "ir-commands":
                if (
                    not isinstance(form, dict)
                    or set(form) != {"entity_id"}
                    or not isinstance(form["entity_id"], str)
                ):
                    return failure("Choose one IR emitter.")
                emitter = form["entity_id"]
            account = self.profile.data.get("home_assistant")
            result = await ir_catalog(self.devices, self.active_wifi(), emitter)
            self.check_pairing_access(owner)
            if account is not self.profile.data.get("home_assistant"):
                return failure("Home Assistant changed. Read the IR list again.", 409)
            return web.json_response(result)
        if action == "remote-settings":
            return await self.remote_settings(form, owner)
        if action == "volume-limit":
            return await self.set_volume_limit(form, owner)
        if pairing:
            return await self.pair(action, form, device, owner)
        return await self.manage(action, form)

    async def read(self, action, local, owner):
        if action == "buttons":
            return await self.buttons()
        if action == "state":
            return await self.live_state(local, owner=owner)
        if action == "scene-history":
            if not self.dial or not self.dial.history.events:
                return failure("Select a scene before saving a report.", 409)
            return web.json_response(self.dial.history.report())
        if local and action == "panel" and self.dial:
            return web.Response(body=await self.dial.panel(), content_type="application/octet-stream")
        if self.enable_simulator and action == "observed":
            sample = self.devices.observed()
            if not sample:
                return failure("No current readings. Refresh the equipment readings first.", 409)
            return web.json_response(sample)
        return failure("Unknown request.", 404)

    def check_pairing_access(self, owner):
        if asyncio.current_task().cancelling():
            raise Problem("Pairing cancelled.")
        if owner is not None and (
            not self.lan.active or owner != self.lan.pairing_owner or not self.lan.authorized(owner)
        ):
            raise Problem("Pairing session ended. Confirm your Webmin password to connect equipment.")

    async def pair(self, action, form, device, owner):
        if action == "cancel-pairing":
            self.pairings.cancel(form["device"], form["attempt"], owner)
            return web.json_response({})
        if action == "assign" and not self.dial:
            raise Problem("Fix and reload the USB settings before changing Home Assistant.")

        def check_pairing():
            self.check_pairing_access(owner)
            if device or action == "denon":
                self.devices.check_replacement(device or action, form)

        if device:
            check_pairing()
            return await self.enroll(action, form, owner, check_pairing)
        wifi = await self.wifi()
        check_pairing()
        if action == "discover":
            rows, failed = await discovery.scan(wifi, form["device"])
            check_pairing()
            # Report only matches to actual replies. Never expose the stored profile to Webmin.
            saved = self.devices.saved_addresses()
            for item in rows:
                item["saved"] = saved.get(item["device"]) == item.get("origin", item["host"])
            return web.json_response({"devices": rows, "failed": failed})

        # Denon verifies the model directly, without a multi-step pairing prompt.
        # A replacement also changes the live volume policy. Serialize it with dial input.
        previous = self.volume_limit()
        dial = self.dial if previous else None
        async with dial.lock if dial else contextlib.nullcontext():
            try:
                await self.devices.link("denon", form, wifi, owner, check_pairing)
                self.monitor.finish_recording(discard=True)
            finally:
                if dial and previous != self.volume_limit():
                    dial.links_changed()
        self.remember_wifi(wifi)
        await self.start_live()
        return await self.live_state(owner is None, owner=owner)

    async def manage(self, action, form):
        """Local settings and process controls. Remote pairing never grants these actions."""
        if action == "password":
            if self.lan.busy:
                raise Problem("Wait for sharing to finish starting.")
            await self.lan.set_password(await self.wifi(), form["password"])
        elif action == "folder":
            os.startfile(self.profile.usb)
        elif action == "reload":
            await self.reload_settings()
        elif action == "watch":
            if form["active"] is True:
                await self.start_live()
            else:
                await self.monitor.stop()
        elif action == "quit":
            self.stop.set()
        elif action == "stop":
            await self.lan.stop()
        elif action == "refresh":
            await self.monitor.stop()
            await self.start_live(manual=True)
        elif action in ("share", "forget"):
            wifi = await self.wifi()
            if action == "share":
                await self.lan.start(self.listener, wifi, form.get("password", ""))
            else:
                await self.forget(form["device"])
            self.remember_wifi(wifi)
        else:
            return failure("Unknown request.", 404)
        return await self.live_state(True)

    async def forget(self, name):
        if name == "home_assistant" and not self.dial:
            raise Problem("Fix and reload the USB settings before changing Home Assistant.")
        dial = self.dial if name in ("denon", "home_assistant") else None
        if dial and dial.lock.locked():
            raise Problem("Wait for the current request before changing links.")
        async with dial.lock if dial else contextlib.nullcontext():
            self.pairings.discard(name)
            await self.monitor.stop()
            try:
                async with self.devices.locks[name]:
                    self.profile.set(name, {})
                    if name == "denon":
                        self.monitor.finish_recording(discard=True)
                    self.devices.blocked.discard(name)
                    self.devices.last.pop(name, None)
            finally:
                if dial:
                    dial.links_changed()
                await self.start_live()

    async def watch(self):
        probe = WifiProbe()
        try:
            while not self.stop.is_set():
                showing_settings = self.dial and self.dial.page in ("settings", "network")
                current = None
                if self.lan.site or self.monitor.wifi or showing_settings:
                    current = await probe.read()
                    await self.lan.check(current)
                    await self.monitor.check(current)
                    if self.monitor.wifi:
                        self.wifi_checked = time.monotonic()
                else:
                    await probe.close()
                capture = self.monitor.recording
                if capture and capture.owner is not None and capture.owner not in self.lan.sessions:
                    self.monitor.finish_recording(discard=True)
                # Feed changes to the panel even with no browser connected.
                # A stopped board reboots on a fresh browser read, never on input.
                dial = self.dial
                if dial and dial.board.running and not dial.lock.locked():
                    dial.network = self.lan.dial_status(current) if current or showing_settings else {}
                    with contextlib.suppress(SettingsError):
                        await dial.frame(self.devices.readings())
                if not self.lan.site and time.monotonic() - self.portal.last_seen > 1800:
                    return
                with contextlib.suppress(TimeoutError):
                    await asyncio.wait_for(self.stop.wait(), 3)
        finally:
            await probe.close()
