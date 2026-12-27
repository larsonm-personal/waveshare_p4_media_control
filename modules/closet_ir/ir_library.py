"""Saved media remote buttons. No network calls and no ESPHome dependencies."""

import json
import re
from pathlib import Path

from .waveform import checked_capture, checked_signal

DEFAULT_PATH = Path(__file__).with_name("commands.local.json")


def load(path=DEFAULT_PATH):
    if not path.exists():
        return {}
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or data.get("version") != 1 or not isinstance(data.get("commands"), dict):
        raise ValueError("Expected a version 1 IR command library")
    return data["commands"]


def save(name, boot_id, capture_id, frame, carrier_hz, path=DEFAULT_PATH):
    signal = checked_capture(frame, boot_id, capture_id, carrier_hz)
    return save_signal(name, signal, path)


def save_signal(name, signal, path=DEFAULT_PATH, *, origin=None):
    """Save one new entry. Source metadata stays out of the transmitter payload."""
    if not re.fullmatch(r"[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*", name):
        raise ValueError("Use a name such as panasonic.info")
    signal = checked_signal(signal)
    commands = load(path)
    if name in commands:
        raise ValueError(f"{name} already exists. Pick a new name or review the library.")
    commands[name] = {**signal, "origin": origin} if origin else signal
    data = {"version": 1, "commands": commands}
    temp = path.with_suffix(".json.tmp")
    temp.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    temp.replace(path)
    return signal


def entry(name, path=DEFAULT_PATH):
    commands = load(path)
    if name not in commands:
        raise ValueError(f"Unknown IR command {name}")
    return commands[name]


def lookup(name, path=DEFAULT_PATH):
    return checked_signal(entry(name, path))
