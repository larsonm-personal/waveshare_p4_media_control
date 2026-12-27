"""Run one transaction through the native Denon client."""

import asyncio
import json
import re
import subprocess

from ..errors import Problem
from ..paths import READER
from .monitor import Sample


class MainZone(Sample):
    """An immediate read can reuse, but never extend, the last format sample."""

    def __init__(self, zone, previous):
        super().__init__(zone)
        self.formats = None
        if (
            previous
            and zone.get("on")
            and all(zone.get(k) == previous.value.get(k) for k in ("input", "sound"))
        ):
            self.formats = previous.formats if isinstance(previous, MainZone) else previous

    def current(self, now):
        zone = super().current(now)
        if not zone.get("on") or not self.formats:
            return zone
        old = self.formats.current(now)
        return {**zone, **{k: old[k] for k in ("signal", "compression_limit") if k in old}}


async def receiver(host, model, command=None):
    return await _run(host, model, ["--apply"] if command else [], command)


async def main_zone(host, model):
    """Check identity and main-zone state without waiting for signal diagnostics."""
    return await _run(host, model, ["--zone"])


async def audio_report(host, model):
    """Take one fresh, read-only snapshot. Never substitute the last poll for a missing signal."""
    reading = await receiver(host, model)
    if not reading["on"]:
        raise Problem("The Denon is in standby. Check again when it is already on.")
    signal = reading.get("signal", {})
    if not reading.get("input") or not signal.get("codec"):
        raise Problem("Wait for a steady audio signal on the Denon, then read again.")

    def setting(value):
        return {"value": value} if value is not None and value != "" else {"issue": "Unavailable"}

    return {
        "model": model,
        "input": reading["input"],
        "codec": signal["codec"],
        "rate": signal.get("rate"),
        "compression_limit": reading.get("compression_limit"),
        "settings": {
            "sound": setting(reading.get("sound")),
            "channels": setting(", ".join(signal.get("channels", []))),
            **{
                key: setting(signal.get(key))
                for key in (
                    "compression",
                    "loudness",
                    "dynamic_eq",
                    "dynamic_volume",
                    "hdmi_in",
                    "hdr_in",
                    "hdmi_out",
                    "hdr_out",
                )
            },
        },
    }


async def scene_inputs(host, model, scenes):
    """Compare the compiled routes with one main-zone snapshot, including unused sources."""
    inputs = await _run(host, model, ["--inputs"])
    by_name = {item["input"]: item for item in inputs if "input" in item}
    used = {scene["input"] for scene in scenes if "input" in scene}
    return {
        "scenes": [
            {
                "label": scene["label"],
                "input": scene.get("input"),
                "reported": by_name.get(scene.get("input")),
            }
            for scene in scenes
        ],
        "other": [item for item in inputs if item.get("input") not in used],
    }


async def _run(host, model, options, command=None):
    if not re.fullmatch(r"[a-zA-Z0-9 -]{3,48}", model):
        raise Problem("Enter the Denon model shown on the receiver.")
    status, data = await _reader([host, model, *options], command)
    if command and status:
        raise Problem(
            "The receiver changed or could not accept that command. Check the current level and input."
        )
    if status:
        raise Problem("Check the Denon address, model and network standby setting.")
    return json.loads(data)


async def recording(samples):
    """Export only the native recorder's public fields, with session-local input aliases."""
    status, data = await _reader(["--record"], samples)
    if status or not data:
        raise Problem("Could not prepare the Denon recording. Check the puck_receiver build.")
    return data.decode("utf-8")


async def _reader(arguments, payload):
    proc = await asyncio.create_subprocess_exec(
        READER,
        *arguments,
        stdin=subprocess.PIPE if payload is not None else subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        creationflags=subprocess.CREATE_NO_WINDOW,
    )
    try:
        async with asyncio.timeout(12):
            data, _ = await proc.communicate(json.dumps(payload).encode() if payload is not None else None)
    finally:
        if proc.returncode is None:
            proc.kill()
            await proc.wait()
    return proc.returncode, data
