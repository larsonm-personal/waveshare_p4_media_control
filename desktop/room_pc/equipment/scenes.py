"""Transport for the P4 scene worker. No scene selection, sequencing or retry policy here."""

import asyncio
import time

from modules.ha_client import set_power, valid_id

from ..addresses import address
from ..errors import Problem, SettingsError, Unauthorized
from . import home_assistant as ha
from .denon import receiver


def switch_links(devices):
    account = devices.profile.data.get("home_assistant")
    if not devices.linked("home_assistant", account):
        return {}
    links = account["switches"]
    ids = [link["entity_id"] for link in links.values()]
    return {
        role: entity
        for role, link in links.items()
        if role in devices.profile.roles
        and valid_id(entity := link["entity_id"])
        and ids.count(entity) == 1
        and (entity.startswith("switch.") or role in devices.profile.drive.accessories)
    }


async def sample(devices, wifi, connected):
    # Read the whole protected switch set on one pass. Never renew the other
    # outlet by reading just one, or reuse an earlier main-zone-only sample.
    denon, outlets = await asyncio.gather(
        devices.scene_read("denon", wifi, connected), devices.scene_read("home_assistant", wifi, connected)
    )
    return {"denon": denon, "home_assistant": outlets}


def observation(devices, starts):
    now = time.monotonic()
    # Associate times with the exact polls that produced the values on UART.
    # A manual refresh or volume read may have replaced one while we waited.
    ages = {}
    for name, poll in starts.items():
        if poll and devices.last.get(name) is poll[0]:
            ages[name] = int((now - poll[1]) * 1000)
    if "denon" in ages:
        # This is a full read. Date diagnostics from its start, never the
        # later zone confirmation or a main-zone-only refresh.
        ages["signal"] = ages["denon"]
    # The LG subscription owns its socket and updates every second.
    if tv := devices.last.get("tv"):
        ages["tv"] = int((now - tv.received) * 1000)
    return {
        "age_ms": ages,
        "denon": devices.linked("denon", devices.profile.data.get("denon")),
        "tv": devices.linked("tv", devices.profile.data.get("tv")),
        "tv_power": False,
        "switches": dict.fromkeys(switch_links(devices), True),
    }


async def send(devices, wifi, action, shown):
    """Accept only an absolute scene setter. One-shot actions use the ordinary input path."""
    name = action["device"]
    record = devices.profile.data.get(name)
    if name not in ("denon", "home_assistant") or not devices.linked(name, record):
        return "blocked"
    current = devices.readings()
    if devices.locks[name].locked() or any(
        current.get(peer) != shown.get(peer) for peer in ("denon", "tv", "home_assistant")
    ):
        return "unchanged"  # A competing poll won. Recheck before another attempt.
    async with devices.locks[name], asyncio.timeout(4):
        if name == "denon":
            if action["key"] not in (
                "power",
                "input",
                "mode",
                "compression",
                "loudness",
                "dynamic-eq",
                "dynamic-volume",
            ):
                return "blocked"
            host = address(record["host"], wifi.network)
            result = await receiver(host, record["model"], {**action, "shown": shown[name]})
            return result["delivery"]
        role = action["target"]
        entity = switch_links(devices).get(role)
        if not entity or action["key"] != "switch":
            return "blocked"
        url, token = ha.saved_access(record, wifi)
        try:
            return await ha.request(set_power(url, token, entity, action["value"]))
        except Unauthorized as error:
            devices.reject(name, record, error)
            return "blocked"


async def drive_scene(room, dial, run, wifi):
    """Keep the dial free for cancellation during both reads and writes."""
    devices = room.devices
    history_run = dial.history.run
    links = {name: devices.profile.data.get(name) for name in ("denon", "tv", "home_assistant")}

    def connected():
        return (
            wifi is not None
            and room.active_wifi() is wifi
            and all(devices.profile.data.get(name) is record for name, record in links.items())
        )

    def current():
        return dial is room.dial and dial.board.running and dial.pending_scene == run

    async def deliver(action, shown):
        # Give a tap queued during the P4 exchange its turn before dispatch.
        async with dial.lock:
            if not current() or not connected():
                return "blocked"
        try:
            outcome = await send(devices, wifi, action, shown)
        except (Problem, OSError, ValueError):
            outcome = "blocked"
        # An outstanding write may finish after Cancel or a replacement.
        # Record its reply against the original run without resuming that run.
        dial.history.delivery(history_run, outcome)
        return outcome

    try:
        # A replacement must take its first readings after the previous write
        # finishes. Cancelling a local HTTP wait cannot undo a remote command.
        if room.scene_write and not room.scene_write.done():
            await asyncio.shield(room.scene_write)
        while current():
            await asyncio.sleep(dial.scene["check_ms"] / 1000)
            starts = await sample(devices, wifi, connected) if connected() else {}
            async with dial.lock:
                if not current():
                    return
                readings = devices.readings()
                report = {"scene_run": run, "readings": readings}
                if connected():
                    report["scene_poll"] = observation(devices, starts)
                else:
                    report["scene_disconnected"] = True
                result = await dial.board.request(report)
                dial.publish(result, readings)
                if "scene_action" not in result:
                    continue

            # Only the bounded device request survives a Cancel tap. The old
            # scene cannot send its receipt, a retry or the next step.
            room.scene_write = asyncio.create_task(deliver(result["scene_action"], readings))
            delivery = await asyncio.shield(room.scene_write)
            async with dial.lock:
                if not current():
                    return
                readings = devices.readings()
                receipt = await dial.board.request(
                    {
                        "scene_run": run,
                        "scene_delivery": delivery,
                        "scene_disconnected": not connected(),
                        "readings": readings,
                    }
                )
                dial.publish(receipt, readings)
    except SettingsError:
        # The P4 lost its current session. Never restart a scene after a new boot.
        dial.current = None
