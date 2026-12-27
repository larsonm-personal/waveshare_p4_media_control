"""Read one Cast receiver's HDMI, app and volume reports without launching an app."""

import argparse
import json
import math
import re
import sys
from contextlib import contextmanager
from dataclasses import asdict, dataclass

from pychromecast import Chromecast
from pychromecast.const import MESSAGE_TYPE
from pychromecast.controllers.media import TYPE_GET_STATUS, TYPE_MEDIA_STATUS
from pychromecast.dial import get_device_info
from pychromecast.error import PyChromecastError
from pychromecast.models import CastInfo, HostServiceInfo
from pychromecast.response_handler import WaitResponse


@dataclass(frozen=True)
class Playback:
    state: str
    position_ms: int | None = None
    duration_ms: int | None = None
    rate: float | None = None
    stream_type: str | None = None
    content_type: str | None = None
    codecs: str | None = None
    title: str | None = None


def number(value):
    if type(value) in (int, float) and math.isfinite(value) and value >= 0:
        return value
    return None


def playback(response, *, include_title=False):
    """Decode only this response. A player can switch items between samples."""
    if not response or response.get(MESSAGE_TYPE) != TYPE_MEDIA_STATUS:
        return None
    items = response.get("status") or []
    if len(items) != 1 or not isinstance(items[0], dict):
        return None
    item = items[0]
    state = item.get("playerState")
    if state == "IDLE":
        return Playback(state)
    if state not in ("PLAYING", "PAUSED", "BUFFERING"):
        return None
    media = item.get("media") or {}
    stream = media.get("streamType")
    position = number(item.get("currentTime"))
    duration = number(media.get("duration")) if stream != "LIVE" else None
    # Only report explicit format fields. A container alone cannot identify a codec.
    mime, _, params = (media.get("contentType") or "").partition(";")
    codecs = re.search(r'(?:^|;)\s*codecs\s*=\s*"?([\w., -]+)', params, re.IGNORECASE)
    title = (media.get("metadata") or {}).get("title") if include_title else None
    return Playback(
        state,
        round(position * 1000) if position is not None else None,
        round(duration * 1000) if duration else None,
        number(item.get("playbackRate")),
        stream,
        mime.strip() or None,
        codecs.group(1).strip() if codecs else None,
        title[:160] if isinstance(title, str) else None,
    )


def current_media(client, app, include_title):
    # MediaController.update_status can launch the default app if the namespace
    # disappears. send_app_message only addresses a channel that's already open.
    namespace = client.media_controller.namespace
    session = (app.get("sessionId"), app.get("transportId"))
    if not all(session) or session != (client.session_id, client.destination_id):
        return None
    if namespace not in client.app_namespaces:
        return None
    reply = WaitResponse(2, "media status")
    try:
        client.send_app_message(namespace, {MESSAGE_TYPE: TYPE_GET_STATUS}, callback_function=reply.callback)
        reply.wait_response()
    except (PyChromecastError, OSError):
        return None
    if session != (client.session_id, client.destination_id):
        return None
    return playback(reply.response, include_title=include_title)


@dataclass(frozen=True)
class Reading:
    manufacturer: str | None
    model: str | None
    hdmi_standby: bool | None
    active_input: bool | None
    cast_app_id: str | None
    volume_level: float | None
    volume_step: float | None
    volume_control: str | None
    muted: bool | None
    playback: Playback | None = None


def snapshot(cast: Chromecast, *, media=False, include_title=False) -> Reading:
    """Use the raw status fields. PyChromecast can default an absent standby flag to true."""
    reply = WaitResponse(3, "receiver status")
    cast.socket_client.receiver_controller.update_status(callback_function=reply.callback)
    reply.wait_response()
    status = (reply.response or {}).get("status")
    if not isinstance(status, dict):
        raise OSError("No Cast receiver status")
    volume = status.get("volume") or {}
    apps = status.get("applications") or []
    player = None
    if media and len(apps) == 1:
        player = current_media(cast.socket_client, apps[0], include_title)
    return Reading(
        cast.cast_info.manufacturer,
        cast.cast_info.model_name,
        status.get("isStandBy"),
        status.get("isActiveInput"),
        apps[0].get("appId") if apps else None,
        volume.get("level"),
        volume.get("stepInterval"),
        volume.get("controlType"),
        volume.get("muted"),
        player,
    )


@contextmanager
def connect(host: str):
    """Connect to one known Cast host. Never discover or start other devices."""
    device = get_device_info(host, timeout=4)
    if not device or not device.uuid:
        raise OSError("Cast device unavailable")
    service = HostServiceInfo(host, 8009)
    info = CastInfo(
        {service},
        device.uuid,
        device.model_name,
        device.friendly_name,
        host,
        service.port,
        device.cast_type,
        device.manufacturer,
    )
    cast = Chromecast(info, tries=1, timeout=4)
    try:
        cast.wait(timeout=6)
        yield cast
    finally:
        cast.disconnect(timeout=3)


def read(host: str, *, media=False, include_title=False) -> Reading:
    with connect(host) as cast:
        return snapshot(cast, media=media, include_title=include_title)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host", help="Address of one local Cast receiver")
    parser.add_argument("--media", action="store_true", help="Ask an existing Cast app for playback status")
    parser.add_argument("--title", action="store_true", help="Include the reported title with playback")
    args = parser.parse_args()
    try:
        media = args.media or args.title
        result = asdict(read(args.host, media=media, include_title=args.title))
        if not media:
            result.pop("playback")
        print(json.dumps(result))
        return 0
    except (OSError, ValueError, PyChromecastError):
        print("Cast status unavailable. Power and input are unknown.", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
