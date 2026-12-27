"""Explicit, read-only observations of candidate webOS picture settings."""

import asyncio
import re

from aiowebostv import WebOsClient, WebOsTvCommandError, WebOsTvServiceNotFoundError
from aiowebostv.endpoints import GET_SYSTEM_SETTINGS
from aiowebostv.exceptions import WebOsTvCommandTimeoutError

# These are questions for a particular TV, never a list of supported actions.
GROUPS = {
    "motion": {"truMotionMode": "TruMotion mode", "truMotionJudder": "De-Judder", "truMotionBlur": "De-Blur"},
    "upscaling": {"superResolution": "Super Resolution", "ai_Picture": "AI picture"},
    "brightness": {
        "backlight": "Backlight",
        "brightness": "Brightness",
        "peakBrightness": "Peak brightness",
        "energySaving": "Energy saving",
        "ai_Brightness": "AI brightness",
    },
}


async def _read(client: WebOsClient, key: str) -> dict:
    category = "aiPicture" if key.startswith("ai_") else "picture"
    try:
        async with asyncio.timeout(4):
            reply = await client.request(GET_SYSTEM_SETTINGS, {"category": category, "keys": [key]})
    except (WebOsTvCommandTimeoutError, TimeoutError):
        return {"issue": "Timed out"}
    except WebOsTvServiceNotFoundError:
        return {"issue": "No service"}
    except WebOsTvCommandError as error:
        # aiowebostv can attach the entire TV response to an exception. Never forward it.
        if re.search(
            r"permission denied|insufficient permissions?|access denied|forbidden|not permitted|unauthorized",
            str(error),
            re.IGNORECASE,
        ):
            return {"issue": "Denied"}
        return {"issue": "Request failed"}

    settings = reply.get("settings")
    value = settings.get(key) if isinstance(settings, dict) else None
    if reply.get("returnValue") is not True:
        return {"issue": "Request failed"}
    if isinstance(value, int) or (isinstance(value, str) and re.fullmatch(r"[a-zA-Z0-9_ +.-]{1,48}", value)):
        return {"value": value}
    return {"issue": "Not reported"}


async def read(client: WebOsClient, group: str) -> dict:
    """Read each key separately so an unsupported setting cannot hide its neighbors."""
    keys = ("pictureMode", *GROUPS[group])
    results = await asyncio.gather(*(_read(client, key) for key in keys))
    return dict(zip(keys, results, strict=True))
