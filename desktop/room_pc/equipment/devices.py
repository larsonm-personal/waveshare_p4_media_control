"""Coordinate pairing and current readings for the devices in one room."""

import asyncio
import contextlib
import re
import time
from dataclasses import dataclass

from modules.ha_client import read_entities, valid_id, valid_scene_id

from ..addresses import address
from ..errors import Problem, Unauthorized
from ..storage.credentials import seal, unseal
from . import home_assistant as ha
from . import shield
from .cast import CastWatch
from .denon import receiver
from .lg import current_tv_reading, pair_tv, picture_report, read_tv
from .monitor import ATTEMPTS, Sample


@dataclass(frozen=True, repr=False)
class PendingAccount:
    origin: str
    sealed_token: str
    entities: dict
    owner: str | None


class Equipment:
    def __init__(self, profile):
        self.profile = profile
        self.last = {}
        self.candidate = None
        self.blocked = set()
        self.locks = {name: asyncio.Lock() for name in ("denon", "tv", "shield", "home_assistant")}
        self.cast = CastWatch()
        self.pairing = shield.Pairing()
        self.tv = self.shield = None
        self.tv_session = 0
        self.picture_lock = asyncio.Lock()

    def saved_addresses(self):
        # Only the actual targets belong in pairing review. Omit suggestions,
        # credentials, entity IDs and other local profile fields.
        return {
            name: record["origin" if name == "home_assistant" else "host"]
            for name in self.locks
            if (record := self.profile.data.get(name))
        }

    def check_replacement(self, name, form):
        saved = self.saved_addresses().get(name)
        proposed = form["origin"].rstrip("/") if name == "home_assistant" else form["host"]
        expected = saved if saved != proposed else None
        if form.get("replace") != expected:
            raise Problem("Review the saved and proposed addresses before replacing this connection.")

    async def link(self, name, form, wifi, owner=None, check=None):
        host = address(form["host"], wifi.network)
        # A live LG or Shield subscription owns its lock until disconnect.
        # Pair on a separate socket while the saved connection is still usable.
        if name == "denon":
            # Serialize a model check with just the receiver's polls and commands.
            async with self.locks[name]:
                if check:
                    check()
                reading = await receiver(host, form["model"])
            record = {"host": host, "model": reading["model"]}
        elif name == "shield":
            try:
                record = await self.pairing.finish(host, form["code"], wifi, owner)
            except Exception:
                raise Problem("Shield pairing failed or expired. Request a new code and try again.") from None
            reading = {"model": "Shield"}
        else:
            reading, key = await pair_tv(host)
            record = {"host": host, "model": reading["model"] or "webOS", "key": seal(key, "lg/" + host)}
        if check:
            check()
        self.profile.set(name, record)
        if name == "tv":
            self.tv = None
        elif name == "shield":
            self.shield = None
        self.blocked.discard(name)
        self.last[name] = Sample(reading)

    async def find_switches(self, form, wifi, owner=None, check=None):
        self.candidate = None
        origin, token = ha.enrollment(form, wifi, self.profile.data.get("home_assistant"), owner)
        found = await ha.request(read_entities(origin, token))
        if check:
            check()
        if not found:
            raise Problem("No switches, lights or scenes were visible to this Home Assistant account.")
        self.candidate = PendingAccount(origin, seal(token, "ha/" + origin), found, owner)
        return found

    def assignments(self, origin):
        saved = self.profile.data.get("home_assistant", {})
        if origin != saved.get("origin"):
            return {}
        return {
            role: link["entity_id"]
            for role, link in {**saved["switches"], **saved.get("lighting_scenes", {})}.items()
        }

    async def _read_selection(self, form, owner, check):
        candidate = self.candidate
        if not candidate or candidate.owner != owner:
            raise Problem("Find devices again before saving.")
        origin = candidate.origin
        switches = form["switches"]
        scenes = form.get("lighting_scenes", {})
        lighting = self.profile.drive.lighting if self.profile.drive else {}
        if (
            form["origin"].rstrip("/") != origin
            or set(switches) != set(self.profile.roles)
            or set(scenes) != set(lighting)
        ):
            raise Problem("Check the server and accessory roles.")
        selected = {**switches, **scenes}
        previous = self.assignments(origin)
        chosen = {
            role: previous.get(role) if name == "keep" else name
            for role, name in selected.items()
            if name != ""
        }
        ids = list(chosen.values())
        eligible = self.profile.drive.accessories if self.profile.drive else ()
        for role, name in chosen.items():
            if role in lighting:
                if not valid_scene_id(name):
                    raise Problem("Choose a Home Assistant scene for each lighting role.")
            elif not valid_id(name) or (name.startswith("light.") and role not in eligible):
                raise Problem("Protected outlets require a switch.")
        if len(set(ids)) != len(ids):
            raise Problem("Use a different entity per role.")

        # An existing link may stay in place while its device is temporarily offline.
        def available(rows):
            return all(
                previous.get(role) == name
                or rows.get(name, {}).get("state") in (("ready",) if role in lighting else ("off", "on"))
                for role, name in chosen.items()
            )

        if not available(candidate.entities):
            raise Problem("Choose an available switch, light or scene.")
        fresh = await ha.request(read_entities(origin, unseal(candidate.sealed_token, "ha/" + origin), ids))
        if self.candidate is not candidate:
            raise Problem("The device list changed. Find devices again.")
        if check:
            check()
        return chosen, fresh, available(fresh)

    async def check_links(self, form, owner=None, check=None):
        """Read the proposed channels without publishing them as room readings."""
        chosen, fresh, _ = await self._read_selection(form, owner, check)
        return {role: fresh.get(name, {}).get("state", "unknown") for role, name in chosen.items()}

    async def assign(self, form, owner=None, check=None):
        async with self.locks["home_assistant"]:
            chosen, fresh, available = await self._read_selection(form, owner, check)
            if not available:
                raise Problem("A selected device is unavailable. Choose Check states to review the readings.")
            candidate = self.candidate

            def links(roles):
                return {role: {"entity_id": name} for role, name in chosen.items() if role in roles}

            account = {
                "origin": candidate.origin,
                "token": candidate.sealed_token,
                "switches": links(form["switches"]),
            }
            if scene_links := links(form.get("lighting_scenes", {})):
                account["lighting_scenes"] = scene_links
            self.profile.set("home_assistant", account)
            self.candidate = None
            self.blocked.discard("home_assistant")
            self.last["home_assistant"] = Sample(self.accessory_states(chosen, fresh))

    def accessory_states(self, ids, states):
        # Discovery names can default to the private entity ID. Keep them in setup.
        return {
            role: {"label": self.profile.roles[role], "state": states.get(entity, {}).get("state", "unknown")}
            for role, entity in ids.items()
            if role in self.profile.roles
        }

    def linked(self, name, record):
        return bool(record) and record is self.profile.data.get(name) and name not in self.blocked

    def reject(self, name, record, error):
        if record is self.profile.data.get(name):
            self.blocked.add(name)
            self.last[name] = Sample({"error": str(error)})

    async def refresh(self, name, wifi, *, attempt=0):
        lock = self.locks[name]
        record = self.profile.data.get(name)
        if lock.locked() or not self.linked(name, record):
            return None
        async with lock:
            previous = self.last.get(name)
            try:
                result = await self._observe(name, record, wifi, continuous=bool(attempt))
            except Unauthorized as error:
                self.reject(name, record, error)
                return None
            except Exception as error:
                message = str(error) if isinstance(error, Problem) else "Unavailable. Check the connection."
                result = {"error": message}
                if attempt:
                    # A stream that supplied a reading before disconnecting starts a new retry cycle.
                    failures = 1 if self.last.get(name) is not previous else attempt
                    result.update(attempt=failures, limit=ATTEMPTS)
            # A parallel lighting request can revoke HA during an outlet poll.
            if not self.linked(name, record):
                return None
            self.last[name] = Sample(result)
            return self.last[name]

    async def scene_read(self, name, wifi, connected):
        """A dedicated poll. A monitor refresh or a volume read cannot satisfy it."""
        record = self.profile.data.get(name)
        if not self.linked(name, record):
            return None
        try:
            async with asyncio.timeout(3.5), self.locks[name]:
                # A disconnect can clear the watch while we wait for the
                # device lock or for its reply. Neither may revive an old poll.
                if not connected() or not self.linked(name, record):
                    return None
                started = time.monotonic()
                value = await self._observe(name, record, wifi, continuous=False)
                if connected() and self.linked(name, record):
                    sample = self.last[name] = Sample(value)
                    return sample, started
        except Unauthorized as error:
            if connected():
                self.reject(name, record, error)
        except (Problem, OSError, ValueError):
            pass  # Missing feedback advances the firmware's bounded read budget.
        return None

    async def _observe(self, name, record, wifi, *, continuous):
        if name == "home_assistant":
            origin, token = ha.saved_access(record, wifi)
            ids = {role: item["entity_id"] for role, item in record["switches"].items()}
            # Let individual reads time out before the 3.5 s scene deadline.
            # Rebuild all roles from this pass, including unknowns for lost replies.
            states = await ha.request(
                read_entities(origin, token, ids.values(), allow_partial=True, request_timeout=3)
            )
            return self.accessory_states(ids, states)
        host = address(record["host"], wifi.network)
        if name == "denon":
            return await receiver(host, record["model"])
        if name == "tv":
            key = unseal(record["key"], "lg/" + host)
            try:
                return await read_tv(host, key, self._tv_reading if continuous else None)
            finally:
                self.tv = None
        return await self._shield_readings(host, record, continuous)

    def _tv_reading(self, reading, client):
        if self.tv is not client:
            self.tv_session += 1
        self.tv = client
        self.last["tv"] = Sample(reading)

    async def _shield_readings(self, host, record, continuous):
        try:
            async with shield.connected(host, record) as state:
                self.shield = state
                while True:
                    result = shield.reading(state)
                    if not continuous:
                        return result
                    self.last["shield"] = Sample(result)
                    state.changed.clear()
                    with contextlib.suppress(TimeoutError):
                        await asyncio.wait_for(state.changed.wait(), 2)
        except shield.android_tv.InvalidAuth:
            raise Unauthorized("Shield rejected the saved key. Pair it again.") from None
        except (shield.android_tv.CannotConnect, shield.android_tv.ConnectionClosed, TimeoutError, OSError):
            raise Problem("Shield unavailable. Check its power and network connection.") from None
        finally:
            self.shield = None

    def receiver_route(self):
        avr = self.readings().get("denon", {})
        if not avr.get("on"):
            return {}
        signal = avr.get("signal", {})
        return {
            "input": avr.get("input"),
            "hdmi_in": signal.get("hdmi_in"),
            "hdmi_out": signal.get("hdmi_out"),
        }

    async def picture(self, group):
        # The room watch owns the paired socket. Never connect, wake or pair from a diagnostic.
        client = self.tv
        if not client:
            raise Problem("Connect the LG and wait for live readings.")
        if self.picture_lock.locked():
            raise Problem("A picture reading is in progress.")
        async with self.picture_lock:
            receiver = self.receiver_route()
            report = await picture_report(client, group)
            if client is not self.tv or receiver != self.receiver_route():
                raise Problem("The TV connection or receiver source changed. Take a new reading.")
            return {"session": self.tv_session, "receiver": receiver, **report}

    def readings(self):
        readings = self.device_readings()
        if sample := self.cast.current():
            readings["cast"] = sample
        return readings

    def device_readings(self):
        now = time.monotonic()
        readings = {name: sample.current(now) for name, sample in self.last.items()}
        if self.tv and "tv" in readings:
            readings["tv"] = current_tv_reading(self.tv, readings["tv"])
        # Keep route age separate. Device comparisons before a send should
        # not mistake the passage of time for a change of receiver input.
        if readings.get("tv", {}).get("on"):
            expired = {
                name: True
                for name in ("tv", "denon")
                if readings.get(name, {}).get("on") and now - self.last[name].received >= 5
            }
            if expired:
                readings["expired_inputs"] = expired
        # Only an active receiver can route a player key. Advertise the link,
        # not a player state. The P4 owns the command mapping.
        if readings.get("denon", {}).get("on") and self.linked(
            "home_assistant", self.profile.data.get("home_assistant")
        ):
            readings["ir_ready"] = True
        ha = readings.get("home_assistant")
        if ha is not None and "stale" not in ha and "error" not in ha:
            scenes = self.profile.data.get("home_assistant", {}).get("lighting_scenes", {})
            if scenes:
                readings["lighting_scenes"] = sorted(scenes)
        return readings

    def observed(self, readings=None):
        """Whitelist physical facts only. No addresses, entity IDs or credentials on UART."""
        if readings is None:
            readings = self.readings()
        denon = readings.get("denon", {})
        result = {
            k: denon[k] for k in ("on", "db", "muted", "input", "sound") if k in denon and denon[k] != ""
        }
        # Only processing settings can initialize the simulated receiver.
        # A measured codec belongs to the live input, not the simulated player.
        signal = denon.get("signal", {})
        audio = {
            k: signal[k]
            for k in ("compression", "dynamic_volume", "dynamic_eq", "loudness")
            if signal.get(k) is not None
        }
        if denon.get("on") and audio:
            result["audio"] = audio
        tv = readings.get("tv", {})
        if "on" in tv:
            result["tvOn"] = tv["on"]
        if tv.get("on") and "tv" not in readings.get("expired_inputs", {}):
            port = tv.get("input_id")
            if isinstance(port, str) and re.fullmatch(r"[A-Za-z0-9_-]{1,64}", port):
                result["tvSource"] = {"input": port, "app": False}
            elif tv.get("app_id") and not port:
                result["tvSource"] = {"input": "", "app": True}
        ha = readings.get("home_assistant", {})
        outlets = {
            role: item["state"] == "on"
            for role, item in ha.items()
            if role in self.profile.roles and item.get("state") in ("on", "off")
        }
        if outlets:
            result["outlets"] = outlets
        return result
