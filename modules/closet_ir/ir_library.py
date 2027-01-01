"""Saved media remote buttons. No network calls and no ESPHome dependencies."""

import json
import os
import re
from contextlib import contextmanager
from pathlib import Path
from tempfile import NamedTemporaryFile

from .waveform import checked_capture, checked_signal

DEFAULT_PATH = Path(__file__).with_name("commands.local.json")


@contextmanager
def replacing(path):
    """Finish writing an ignored sibling before replacing the current file."""
    temporary = None
    try:
        with NamedTemporaryFile(dir=path.parent, suffix=f".local{path.suffix}.tmp", delete=False) as temp:
            temporary = Path(temp.name)
            yield temp
            temp.flush()
            os.fsync(temp.fileno())
        temporary.replace(path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def replace_file(path, data):
    with replacing(path) as stream:
        stream.write(data)


def load(path=DEFAULT_PATH):
    if not path.exists():
        return {}
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or data.get("version") != 1 or not isinstance(data.get("commands"), dict):
        raise ValueError("Expected a version 1 IR command library")
    return data["commands"]


def capture_record(frame):
    """Only the local library keeps the node's capture identity and repeat hint."""
    if not isinstance(frame, dict):
        raise ValueError("Missing IR capture details")
    boot, seq = frame.get("boot"), frame.get("id")
    if type(boot) is not int or not 0 <= boot <= 0x7FFFFFFF:
        raise ValueError("Invalid IR capture boot")
    if type(seq) is not int or not 1 <= seq <= 0x7FFFFFFF:
        raise ValueError("Invalid IR capture number")
    result = {"boot": boot, "id": seq}
    if "similar" in frame:
        if type(frame["similar"]) is not bool:
            raise ValueError("Invalid IR repeat flag")
        result["similar"] = frame["similar"]
    return result


def save(name, boot_id, capture_id, frame, carrier_hz, path=DEFAULT_PATH):
    signal = checked_capture(frame, boot_id, capture_id, carrier_hz)
    return save_signal(name, signal, path, capture=frame)


def save_signal(name, signal, path=DEFAULT_PATH, *, origin=None, capture=None):
    """Save one new entry. Source metadata stays out of the transmitter payload."""
    if not re.fullmatch(r"[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*", name):
        raise ValueError("Use a name such as panasonic.info")
    signal = checked_signal(signal)
    commands = load(path)
    if name in commands:
        raise ValueError(f"{name} already exists. Pick a new name or review the library.")
    entry = signal.copy()
    if origin is not None:
        entry["origin"] = origin
    if capture is not None:
        if origin is not None:
            raise ValueError("An imported button cannot be a local capture")
        entry["capture"] = capture_record(capture)
    commands[name] = entry
    data = {"version": 1, "commands": commands}
    replace_file(path, (json.dumps(data, indent=2) + "\n").encode("utf-8"))
    return signal


def entry(name, path=DEFAULT_PATH):
    commands = load(path)
    if name not in commands:
        raise ValueError(f"Unknown IR command {name}")
    return commands[name]


def lookup(name, path=DEFAULT_PATH):
    return checked_signal(entry(name, path))
