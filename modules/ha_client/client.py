"""Explicit Home Assistant REST operations on one caller-approved origin."""

import asyncio

import aiohttp

from .validation import normalize_origin, valid_id, valid_scene_id, valid_token


class Error(Exception):
    """A request or response failed. Diagnostics exclude credentials and response bodies."""


class AccessDenied(Error):
    """The server rejected the credential or the requested permission."""


def _session(origin, token, timeout):
    if not valid_token(token):
        raise Error("Check the Home Assistant token.")
    try:
        base = normalize_origin(origin)
    except ValueError:
        raise Error("Check the Home Assistant origin.") from None
    return aiohttp.ClientSession(
        base_url=base,
        headers={"Authorization": "Bearer " + token},
        timeout=aiohttp.ClientTimeout(total=timeout),
    )


async def _get(client, entity=None):
    path = "/api/states" if entity is None else "/api/states/" + entity
    async with client.get(path, allow_redirects=False) as response:
        if response.status in (401, 403):
            raise AccessDenied("Access denied. Check the token in Home Assistant.")
        if response.status == 404 and entity is not None:
            return None
        if response.status != 200:
            raise Error("Check the origin. Home Assistant must answer directly.")
        result = await response.json()
        if entity is None:
            if not isinstance(result, list):
                raise Error("Home Assistant returned an invalid state list.")
        elif not isinstance(result, dict) or result.get("entity_id") != entity:
            raise Error("Home Assistant returned a different device.")
        return result


_FAILED = object()


async def _read_available(client, entity):
    try:
        return await _get(client, entity)
    except AccessDenied:
        raise  # A rejected account invalidates the entire batch.
    except (Error, aiohttp.ClientError, TimeoutError, ValueError):
        return _FAILED


async def read_entities(origin, token, entities=None, *, allow_partial=False, request_timeout=9):
    """List entities or read selected IDs. Partial reads omit individually failed responses."""
    try:
        async with _session(origin, token, request_timeout) as client:
            if entities is None:
                rows = await _get(client)
            else:
                names = list(entities)
                if any(not (valid_id(name) or valid_scene_id(name)) for name in names):
                    raise Error("Check the Home Assistant entity IDs.")
                read = _read_available if allow_partial else _get
                rows = await asyncio.gather(*(read(client, name) for name in names))
                if rows and all(row is _FAILED for row in rows):
                    raise Error("Could not read Home Assistant states.")
    except (aiohttp.ClientError, TimeoutError, ValueError):
        raise Error("Could not read Home Assistant states.") from None

    result = {}
    for item in rows:
        if not isinstance(item, dict):
            continue
        name = item.get("entity_id")
        if not valid_id(name) and not valid_scene_id(name):
            continue
        state = item.get("state")
        if state != "unavailable":
            if valid_scene_id(name):
                # A scene usually reports a timestamp, never a power reading.
                state = "ready"
            elif state not in ("off", "on"):
                state = "unknown"
        attributes = item.get("attributes")
        label = attributes.get("friendly_name") if isinstance(attributes, dict) else None
        result[name] = {"label": label or name, "state": state}
    return result


async def set_power(origin, token, entity, value):
    """Submit one absolute on/off request. Confirm the result with read_entities."""
    if not valid_id(entity) or value not in ("on", "off"):
        raise Error("Check the switch or light and its requested power.")
    domain = entity.split(".", 1)[0]
    return await _call_service(origin, token, f"{domain}/turn_{value}", entity)


async def activate_scene(origin, token, entity):
    """Submit once. A scene activation has no on/off readback and must never be replayed."""
    if not valid_scene_id(entity):
        raise Error("Check the Home Assistant scene.")
    return await _call_service(origin, token, "scene/turn_on", entity)


async def _call_service(origin, token, service, entity, **fields):
    try:
        async with (
            _session(origin, token, 3) as client,
            client.post(
                f"/api/services/{service}", json={"entity_id": entity, **fields}, allow_redirects=False
            ) as response,
        ):
            if response.status in (401, 403):
                raise AccessDenied("Check the Home Assistant token.")
            if response.status == 200:
                await response.read()
                return "sent"
            if response.status < 500:
                raise Error("Home Assistant refused the command.")
    except (aiohttp.ClientError, TimeoutError):
        pass
    return "uncertain"
