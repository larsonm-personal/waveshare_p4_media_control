"""Only explicit input reaches these live transports. No command replay on reconnect."""

import asyncio

from modules.ha_client import activate_scene, read_entities, set_power, valid_id

from ..addresses import address
from ..errors import Problem, Unauthorized
from . import home_assistant as ha
from . import shield
from .denon import MainZone, main_zone, receiver
from .handsets import infrared
from .lg import tv_reading
from .monitor import Sample

LEVEL_KEYS = ("volume", "mute", "level_read")


async def check_player_input(devices, require_wifi, shown, action):
    """Confirm the input the P4 used. Never redirect an old press to the new player."""
    tv = devices.tv
    record = devices.profile.data.get("denon")
    expected = shown.get("denon", {}).get("input")
    if not expected or not shown["denon"].get("on") or not devices.linked("denon", record):
        raise Problem("Check the Denon input before using the player.")
    try:
        # Include time waiting for a background poll. Never use that poll as the check.
        async with asyncio.timeout(1), devices.locks["denon"]:
            if not devices.linked("denon", record) or devices.readings().get("denon") != shown["denon"]:
                raise Problem("The receiver changed. Try again.")
            previous = devices.last["denon"]
            host = address(record["host"], require_wifi().network)
            zone = await main_zone(host, record["model"])
            require_wifi()
            if devices.last.get("denon") is not previous or not devices.linked("denon", record):
                raise Problem("The receiver connection changed. Try again.")
            devices.last["denon"] = MainZone(zone, previous)
    except TimeoutError:
        raise Problem("Denon input check timed out. No key sent.") from None
    if not zone.get("on") or zone.get("input") != expected:
        raise Problem("Denon input changed or receiver is off. No key sent.")
    current = devices.readings()
    tv_changed = action.get("check_tv_input") and (
        devices.tv is not tv or "tv" in current.get("expired_inputs", {})
    )
    if devices.pairing.pending or tv_changed or current.get("tv") != shown.get("tv"):
        raise Problem("Player selection changed or pairing is in progress. Try again.")


async def send(devices, require_wifi, action, shown):
    device = action["device"]
    key = action["key"]
    if device == "home_assistant":
        return await accessory(devices, require_wifi, action)
    if device in ("roku", "disc") and action.get("routed") and shown.get("ir_ready"):
        account = devices.profile.data.get("home_assistant")
        await check_player_input(devices, require_wifi, shown, action)
        if not devices.linked("home_assistant", account):
            raise Problem("Home Assistant changed. No key sent.")
        return await infrared(devices, require_wifi(), action)
    if device not in ("denon", "tv", "shield"):
        raise Problem("Reconnect to the room and refresh before using the remote.")
    record = devices.profile.data.get(device)
    if not record or not shown.get(device, {}).get("on"):
        raise Problem("Connect this device and turn it on first.")
    host = address(record["host"], require_wifi().network)
    if action.get("routed"):
        await check_player_input(devices, require_wifi, shown, action)
    if devices.readings().get(device) != shown[device]:
        raise Problem("The device changed. Try again.")
    if device == "tv":
        tv = devices.tv
        if tv and key == "input" and "input" in action:
            delivery = await tv.select_input(action["input"])
            if tv is not devices.tv:
                return {"delivery": "uncertain"}
            if delivery in ("confirmed", "unchanged"):
                devices.last["tv"] = Sample(tv_reading(tv.snapshot()))
            return {"delivery": delivery}
        if not tv or not await tv.press(key):
            raise Problem("Connect the TV to use its remote.")
        return "Sent to LG TV."
    if device == "shield":
        if not devices.shield or not shield.press(devices.shield, shown["shield"], key):
            raise Problem("Shield unavailable or the app changed. Check the screen and try again.")
        return f"Sent {key} to Shield via Android TV Remote."

    async with asyncio.timeout(5):
        async with devices.locks["denon"]:
            require_wifi()
            if (
                record is not devices.profile.data.get("denon")
                or devices.readings().get("denon") != shown["denon"]
            ):
                raise Problem("The receiver changed. Try again.")
            command = {**action, "shown": shown["denon"]}
            if key in LEVEL_KEYS:
                try:
                    result = await receiver(host, record["model"], command)
                except (Problem, OSError, TimeoutError, asyncio.CancelledError):
                    devices.last.pop("denon", None)
                    raise
                require_wifi()
                previous = devices.last.pop("denon", None)
                if "zone" in result:
                    devices.last["denon"] = MainZone(result["zone"], previous)
                return {"level_result": result["level_result"], "readings": devices.readings()}
            result = await receiver(host, record["model"], command)
            if key == "menu":
                # A press has no decoder readback. Keep the displayed sample until
                # the next poll. Each new press rechecks the main zone before sending.
                return result
            require_wifi()
            devices.last.pop("denon", None)
            if key == "input":
                return result
            reading = await receiver(host, record["model"])
            require_wifi()
            devices.last["denon"] = Sample(reading)
            if key == "compression":
                # Include a fresh read even when the receiver lost the write reply.
                return {"delivery": result["delivery"], "readings": devices.readings()}
    return "Sent to Denon."


async def lighting(devices, wifi, role):
    """One request, independent of the outlet monitor and its feedback lock."""
    name = "home_assistant"
    account = devices.profile.data.get(name)
    if not devices.linked(name, account) or role not in devices.profile.drive.lighting:
        raise Problem("Check the Home Assistant lighting link.")
    entity = account.get("lighting_scenes", {}).get(role, {}).get("entity_id")
    url, token = ha.saved_access(account, wifi)
    try:
        delivery = await ha.request(activate_scene(url, token, entity))
    except Unauthorized as error:
        devices.reject(name, account, error)
        raise
    return "accepted" if delivery == "sent" else "uncertain"


async def accessory(devices, require_wifi, action):
    """Resolve only a firmware-approved role. The board owns comparison, timing and retries."""
    name = "home_assistant"
    role = action["target"]
    account = devices.profile.data.get(name)

    def require_link():
        if not devices.linked(name, account):
            raise Problem("Check the Home Assistant connection.")
        return require_wifi()

    async with devices.locks[name]:
        wifi = require_link()
        links = account["switches"]
        entity = links.get(role, {}).get("entity_id")
        if (
            role not in devices.profile.drive.accessories
            or not valid_id(entity)
            or sum(link["entity_id"] == entity for link in links.values()) != 1
            or action["key"] not in ("check", "switch")
        ):
            raise Problem("Check the accessory assignment.")
        url, token = ha.saved_access(account, wifi)
        delivery = "checked"
        try:
            if action["key"] == "switch":
                delivery = await ha.request(set_power(url, token, entity, action["value"]))
                require_link()
            states = await ha.request(read_entities(url, token, [entity]))
        except Unauthorized as error:
            require_link()
            devices.reject(name, account, error)
            raise
        except (Problem, TimeoutError, OSError, ValueError):
            states = {}
            if delivery == "checked":
                delivery = "blocked"

        require_link()
        # A targeted read must not renew the freshness of the other outlets.
        sample = devices.last.get(name)
        if not sample or role not in devices.readings().get(name, {}):
            sample = devices.last[name] = Sample({})
        sample.value.update(devices.accessory_states({role: entity}, states))
        return {"accessory": delivery, "readings": devices.readings()}
