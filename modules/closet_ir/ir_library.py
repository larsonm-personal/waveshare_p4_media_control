"""Saved media remote buttons. No network calls and no ESPHome dependencies."""
import json
import re
from pathlib import Path

DEFAULT_PATH = Path(__file__).with_name("commands.local.json")


def checked_signal(signal):
    """Check the one-frame format used by ESPHome IR proxy and ir_replay."""
    if not isinstance(signal, dict):
        raise ValueError("Invalid command entry")
    carrier = signal.get("carrier_hz")
    if type(carrier) is not int or not 20000 <= carrier <= 60000:
        raise ValueError("Expected a carrier from 20000 to 60000 Hz")
    timings = signal.get("timings_us")
    if not isinstance(timings, list) or not 3 <= len(timings) <= 7168:
        raise ValueError("Invalid timing count")
    for i, t in enumerate(timings):
        if type(t) is not int or not 0 < abs(t) <= 100000 or (t > 0) != (i % 2 == 0):
            raise ValueError("Expected alternating positive marks and negative spaces")
    # Receiver captures may include the terminal idle interval.
    if timings[-1] < 0:
        timings = timings[:-1]
    if sum(map(abs, timings)) > 1000000:
        raise ValueError("Capture longer than one second. Learn a short button press.")
    return {"carrier_hz": carrier, "timings_us": timings}


def load(path=DEFAULT_PATH):
    if not path.exists():
        return {}
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or data.get("version") != 1 or not isinstance(data.get("commands"), dict):
        raise ValueError("Expected a version 1 IR command library")
    return data["commands"]


def checked_capture(frame, boot_id, capture_id, carrier_hz):
    """A capture ID is meaningful only within the boot that produced it."""
    if "error" in frame:
        raise ValueError(frame["error"])
    if frame["boot"] != boot_id or frame["id"] != capture_id:
        raise ValueError("Boot or capture ID changed. Check history again.")
    if frame["length"] != len(frame["timings_us"]):
        raise ValueError("Incomplete capture")
    return checked_signal({"carrier_hz": carrier_hz, "timings_us": frame["timings_us"]})


def save(name, boot_id, capture_id, frame, carrier_hz, path=DEFAULT_PATH):
    if not re.fullmatch(r"[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*", name):
        raise ValueError("Use a name such as panasonic.info")
    signal = checked_capture(frame, boot_id, capture_id, carrier_hz)
    commands = load(path)
    if name in commands:
        raise ValueError(f"{name} already exists. Pick a new name or review the library.")
    commands[name] = signal
    data = {"version": 1, "commands": commands}
    temp = path.with_suffix(".json.tmp")
    temp.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    temp.replace(path)
    return signal


def lookup(name, path=DEFAULT_PATH):
    commands = load(path)
    if name not in commands:
        raise ValueError(f"Unknown IR command {name}")
    return checked_signal(commands[name])
