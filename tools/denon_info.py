"""Compare front-panel observations with a saved Denon session, entirely offline."""

import argparse
import hashlib
import json
import math
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
READER = ROOT / "build/Release/puck_receiver.exe"

ZONE = {"on", "input", "db", "level", "muted", "sound"}
SIGNAL = {
    "codec",
    "rate",
    "channels",
    "hdmi_in",
    "hdr_in",
    "hdmi_out",
    "hdr_out",
    "compression",
    "loudness",
    "dynamic_eq",
    "dynamic_volume",
}


def replay(path):
    return replay_bytes(path.read_bytes())


def replay_bytes(data):
    # Let the native monitor handle separate diagnostic polls, expiry and standby.
    result = subprocess.run([READER, "--replay"], input=data, capture_output=True, check=False)
    if result.returncode or not result.stdout:
        raise ValueError(
            "Cannot replay this receiver recording. Check the JSONL file and puck_receiver build."
        )
    return [json.loads(row) for row in result.stdout.splitlines()]


def observation(key, value):
    if key not in ZONE | SIGNAL or not value:
        raise ValueError(f"Unknown or empty INFO field: {key}")
    if key in {"on", "muted", "loudness", "dynamic_eq"}:
        if value.casefold() not in {"on", "off"}:
            raise ValueError(f"Use on or off for {key}")
        return value.casefold() == "on"
    if key == "level":
        if not re.fullmatch(r"[0-9]+(?:\.[05])?", value) or float(value) > 98:
            raise ValueError("Enter level on the 0-98 scale in half steps")
        return float(value)
    if key == "db":
        level = float(value)
        if not math.isfinite(level):
            raise ValueError("Use a finite level in dB")
        return level
    if key == "channels":
        channels = value.upper().replace(",", " ").split()
        if not channels or len(set(channels)) != len(channels):
            raise ValueError("List each input channel once")
        return channels
    return value


def agrees(expected, actual):
    if isinstance(expected, list):
        return sorted(expected) == sorted(actual)
    if isinstance(expected, str):
        return expected.casefold() == actual.casefold()
    return expected == actual


def compare(event, text):
    zone = event["denon"]
    signal = zone.get("signal", {})
    fields = {}
    for item in text.split("|"):
        name, _, value = item.partition("=")
        key = name.strip().lower()
        if key in fields:
            raise ValueError(f"Duplicate INFO field: {key}")
        seen = observation(key, value.strip())
        if key in {"level", "db"} and ("level" in fields or "db" in fields):
            raise ValueError("Use one volume scale per reading")
        if key == "level":
            db = zone.get("db")
            actual = db + 80 if zone.get("on") and db is not None else None
        else:
            actual = (zone if key in ZONE else signal).get(key)
        if actual in (None, "", []):
            status = "unavailable"
        else:
            status = "match" if agrees(seen, actual) else "different"
        fields[key] = {"seen": seen, "reported": actual, "status": status}
    return fields


def marked(notes):
    if not isinstance(notes, list):
        raise ValueError("Expected a list of INFO screen notes")
    for note in notes:
        if not isinstance(note, dict) or not isinstance(note.get("note"), str):
            raise ValueError("Expected a list of INFO screen notes")
        # Keep ordinary notes private. Only explicitly marked fields go into the report.
        if note["note"].startswith("INFO "):
            yield note.get("reading"), note["note"][5:], note


def review(events, checks):
    """Tie each saved browser annotation to the exact marked replay observation."""
    rows = []
    totals = {"match": 0, "different": 0, "unavailable": 0}
    used = set()
    for number, text, note in checks:
        if type(number) is not int or not 1 <= number <= len(events) or number in used:
            raise ValueError("Choose distinct reading numbers from this recording, starting at 1")
        used.add(number)
        event = events[number - 1]
        if note is not None and any(note.get(key) != event[key] for key in ("at_ms", "read_ms", "denon")):
            raise ValueError(f"Reading {number} does not match this recording")
        fields = compare(event, text)
        for field in fields.values():
            totals[field["status"]] += 1
        zone = event["denon"]
        if "on" in zone:
            state = "on" if zone["on"] else "standby"
        else:
            state = "expired" if zone.get("stale") else "unavailable"
        rows.append(
            {
                "reading": number,
                "at_ms": event["at_ms"],
                "read_ms": event["read_ms"],
                "state": state,
                "fields": fields,
            }
        )
    if not rows:
        raise ValueError("No comparisons. Start a note with INFO followed by field=value pairs.")
    return {"counts": totals, "readings": rows}


def webmin_checks(document, data, events):
    # Webmin has the raw recording. Use the native replay for diagnostic expiry.
    if document.get("sha256") != hashlib.sha256(data).hexdigest():
        raise ValueError("These notes belong to a different receiver recording")
    for number, text, note in marked(document.get("notes")):
        if type(number) is not int or not 1 <= number <= len(events):
            raise ValueError("Invalid Webmin reading number")
        event = events[number - 1]
        if note.get("at_ms") != event["at_ms"]:
            raise ValueError(f"Reading {number} has a different time")
        yield number, text, event


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("recording", type=Path, help="Saved receiver JSONL file")
    inputs = parser.add_mutually_exclusive_group(required=True)
    inputs.add_argument("--notes", type=Path, help="INFO screen notes saved from the browser review")
    inputs.add_argument(
        "--check",
        nargs=2,
        action="append",
        metavar=("READING", "FIELDS"),
        help='Compare one reading, e.g. 3 "codec=PCM | channels=FL,FR". May be repeated.',
    )
    args = parser.parse_args(argv)
    data = args.recording.read_bytes()
    events = replay_bytes(data)
    if args.notes:
        document = json.loads(args.notes.read_bytes())
        if isinstance(document, dict):
            return review(events, webmin_checks(document, data, events))
        return review(events, marked(document))
    return review(events, ((int(index), text, None) for index, text in args.check))


if __name__ == "__main__":
    try:
        report = main()
    except (OSError, ValueError) as error:
        raise SystemExit(str(error)) from None
    print(json.dumps(report, indent=2))
    if report["counts"]["different"] or report["counts"]["unavailable"]:
        raise SystemExit(1)
