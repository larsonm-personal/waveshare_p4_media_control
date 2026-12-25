"""Read one Cast receiver's HDMI, app and volume reports without launching an app."""

import argparse
import json
import sys
from dataclasses import asdict, dataclass

from pychromecast import Chromecast
from pychromecast.dial import get_device_info
from pychromecast.error import PyChromecastError
from pychromecast.models import CastInfo, HostServiceInfo
from pychromecast.response_handler import WaitResponse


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


def snapshot(cast: Chromecast) -> Reading:
    """Use the raw status fields. PyChromecast can default an absent standby flag to true."""
    reply = WaitResponse(3, "receiver status")
    cast.socket_client.receiver_controller.update_status(callback_function=reply.callback)
    reply.wait_response()
    status = (reply.response or {}).get("status")
    if not isinstance(status, dict):
        raise OSError("No Cast receiver status")
    volume = status.get("volume") or {}
    apps = status.get("applications") or []
    return Reading(
        cast.cast_info.manufacturer, cast.cast_info.model_name,
        status.get("isStandBy"), status.get("isActiveInput"),
        apps[0].get("appId") if apps else None,
        volume.get("level"), volume.get("stepInterval"),
        volume.get("controlType"), volume.get("muted"),
    )


def read(host: str) -> Reading:
    """Connect to one known Cast host. Never discover or start other devices."""
    device = get_device_info(host, timeout=4)
    if not device or not device.uuid:
        raise OSError("Cast device unavailable")
    service = HostServiceInfo(host, 8009)
    info = CastInfo({service}, device.uuid, device.model_name, device.friendly_name,
                    host, service.port, device.cast_type, device.manufacturer)
    cast = Chromecast(info, tries=1, timeout=4)
    try:
        cast.wait(timeout=6)
        return snapshot(cast)
    finally:
        cast.disconnect(timeout=3)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host", help="Address of one local Cast receiver")
    args = parser.parse_args()
    try:
        print(json.dumps(asdict(read(args.host))))
        return 0
    except (OSError, ValueError, PyChromecastError):
        print("Cast status unavailable. Power and input are unknown.", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
