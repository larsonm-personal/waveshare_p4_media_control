"""Discover Home Assistant IR destinations and submit one named key."""

import re

import aiohttp

from .client import Error, _call_service, _get, _session


def _destination(entity):
    return (
        isinstance(entity, str)
        and len(entity) <= 128
        and re.fullmatch(r"(remote|infrared)\.[a-z0-9_]+", entity)
    )


async def read_remotes(origin, token):
    """Leave generic remote entities as candidates. Only the user knows which send IR."""
    try:
        async with _session(origin, token, 6) as client:
            rows = await _get(client)
    except (aiohttp.ClientError, TimeoutError, ValueError):
        raise Error("Could not read Home Assistant remotes.") from None
    found = {}
    for row in rows:
        entity = row.get("entity_id") if isinstance(row, dict) else None
        if not _destination(entity):
            continue
        attrs = row.get("attributes") or {}
        if entity.startswith("infrared.") and attrs.get("device_class") != "emitter":
            continue
        found[entity] = {
            "label": attrs.get("friendly_name") or entity,
            "unavailable": row.get("state") == "unavailable",
        }
    return found


async def send_ir(origin, token, entity, device, command):
    """One press by name. Never accept a service path or a base64 waveform."""
    if not _destination(entity) or not all(
        isinstance(value, str) and re.fullmatch(r"[a-zA-Z0-9 _.\-]{1,64}", value) and value == value.strip()
        for value in (device, command)
    ):
        raise Error("Check the IR destination, device and command names.")
    service = "remote/send_command" if entity.startswith("remote.") else "puck_ir/send_command"
    return await _call_service(origin, token, service, entity, device=device, command=command)
