"""Translate LG observations and errors for the room and its diagnostic export."""

import asyncio
import re
from contextlib import contextmanager
from dataclasses import asdict

from aiowebostv import WebOsTvConnectionError, WebOsTvPairError

from modules import lg_webos
from modules.lg_webos.picture import GROUPS

from ..errors import Problem, Unauthorized

DISCONNECTED = "TV disconnected. Power unknown."


def tv_reading(view: lg_webos.Reading):
    data = asdict(view)
    if view.on is None:
        del data["on"]
    return data


def current_tv_reading(client: lg_webos.Session, sample):
    """Use the subscribed app and input between monitor ticks without renewing the sample."""
    if sample.get("stale") or "error" in sample:
        return sample
    if not client.connected:
        return {"error": DISCONNECTED}
    return tv_reading(client.snapshot())


async def picture_report(tv: lg_webos.Session, group):
    try:
        report = await tv.picture(group)
    except lg_webos.PictureError as error:
        raise Problem(str(error)) from None

    # Keep personal app titles, HDMI labels and identifiers out of the diagnostic export.
    source = {
        name: value
        for name, value in report.source.items()
        if isinstance(value, str) and re.fullmatch(r"[a-zA-Z0-9_. -]{1,80}", value)
    }
    if not (source.get("input") or source.get("app")):
        raise Problem("Wait for the LG to report a source before taking a reading.")
    return {
        "tv": source,
        "settings": report.settings,
        "labels": {"pictureMode": "Picture preset", **GROUPS[group]},
    }


@contextmanager
def _connection_errors():
    try:
        yield
    except WebOsTvPairError:
        raise Unauthorized("The TV declined the connection. Pair again while it's on.") from None
    except (WebOsTvConnectionError, TimeoutError, OSError):
        raise Problem("TV unreachable. Power unknown. Check the address and LG Connect Apps.") from None


async def pair_tv(host):
    with _connection_errors():
        candidate = await lg_webos.pair(host)
    return tv_reading(candidate.reading), candidate.client_key


async def read_tv(host, key, observe):
    with _connection_errors():
        async with lg_webos.session(host, key) as tv:
            if observe is None:
                return tv_reading(tv.snapshot())
            while tv.connected:
                observe(tv_reading(tv.snapshot()), tv)
                await asyncio.sleep(1)
            raise Problem(DISCONNECTED)
