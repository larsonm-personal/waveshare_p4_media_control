"""Discover Home Assistant IR destinations, read names and submit one key."""

import re

import aiohttp

from .client import AccessDenied, Error, _call_service, _get, _session


def _destination(entity):
    return (
        isinstance(entity, str)
        and len(entity) <= 128
        and re.fullmatch(r"(remote|infrared)\.[a-z0-9_]+", entity)
    )


def _name(value):
    return (
        isinstance(value, str) and re.fullmatch(r"[a-zA-Z0-9 _.\-]{1,64}", value) and value == value.strip()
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


async def read_ir_commands(origin, token, entity):
    """Read only the selected puck_ir emitter. Never probe by sending a key."""
    if not _destination(entity) or not entity.startswith("infrared."):
        raise Error("Select a Home Assistant infrared emitter.")
    try:
        async with (
            _session(origin, token, 6) as client,
            client.post(
                "/api/services/puck_ir/list_commands?return_response",
                json={"entity_id": entity},
                allow_redirects=False,
            ) as response,
        ):
            if response.status == 401:
                raise AccessDenied("Check the Home Assistant token.")
            if response.status == 403:
                raise Error("Home Assistant denied access to this emitter.")
            if response.status in (400, 404):
                raise Error("Install or update puck_ir in Home Assistant to list keys.")
            if response.status != 200:
                raise Error("Home Assistant could not list IR keys.")
            result = await response.json()
    except (aiohttp.ClientError, TimeoutError, ValueError):
        raise Error("Could not read IR keys from Home Assistant.") from None

    # The REST envelope may include unrelated changed states. Only return the named pack.
    data = result.get("service_response") if isinstance(result, dict) else None
    if not isinstance(data, dict):
        raise Error("Home Assistant returned an invalid IR list.")
    if data.get("error") == "denied":
        raise Error("This account cannot control the selected IR emitter.")
    if data.get("error") == "not_emitter":
        raise Error("Home Assistant does not list this ID as an IR emitter.")
    if data.get("error") == "no_pack":
        raise Error("No puck_ir key file is configured for this emitter.")
    devices = data.get("devices")
    if (
        data.get("entity_id") != entity
        or not _name(data.get("ha_version"))
        or not isinstance(data.get("unavailable"), bool)
        or not isinstance(devices, dict)
        or any(
            not _name(device) or not isinstance(keys, list) or not all(map(_name, keys))
            for device, keys in devices.items()
        )
    ):
        raise Error("Check the emitter and key names in the puck_ir response.")
    return {
        "entity_id": entity,
        "ha_version": data["ha_version"],
        "unavailable": data["unavailable"],
        "devices": devices,
    }


async def send_ir(origin, token, entity, device, command):
    """One press by name. Never accept a service path or a base64 waveform."""
    if not _destination(entity) or not _name(device) or not _name(command):
        raise Error("Check the IR destination, device and command names.")
    service = "remote/send_command" if entity.startswith("remote.") else "puck_ir/send_command"
    return await _call_service(origin, token, service, entity, device=device, command=command)
