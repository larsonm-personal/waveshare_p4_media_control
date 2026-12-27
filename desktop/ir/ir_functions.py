"""Organize local IR candidates by function without guessing a device match."""

import re
from collections import defaultdict

# Order on a remote's page. The function index splits the Power section further.
GROUPS = ("Info and menus", "Power", "Inputs and presets", "Playback", "Sound", "Other")
FILTERS = (
    "Inputs and presets",
    "Info and menus",
    "Sound",
    "Power on / off",
    "Toggle or unclear",
    "Playback",
    "Other",
)


def words(label):
    return label.upper().replace("_", " ").strip()


def group_for(label):
    key = words(label)
    if re.search(r"POWER|STANDBY", key) or key in ("ON", "OFF", "ON/OFF"):
        return "Power"
    if re.search(r"INPUT|HDMI|QUICK SELECT|SOURCE|SRC ", key):
        return "Inputs and presets"
    if re.search(r"SKIP|SEARCH BACK|REPLAY", key):
        return "Playback"
    if re.search(r"INFO|STATUS|DISPLAY|OSD|MENU|BACK|RETURN|CURSOR|OPTION|\bENTER|HOME|SETUP", key):
        return "Info and menus"
    if re.search(
        r"\bEQ\b|DYN|AUDIO|SURROUND|VOLUME|VOL\b|SPEAKER|STEREO|DIRECT\b|DOLBY|LEVEL|MUTE|SOUND", key
    ):
        return "Sound"
    if re.search(r"PLAY|PAUSE|STOP|PREV|NEXT|SLOW|REWIND|SUBTITLE|CHAPTER|FWD|FORWARD", key):
        return "Playback"
    return "Other"


def power_filter(labels):
    """One ambiguous alias disqualifies the entire frame from the on/off list."""
    states = set()
    for label in labels:
        key = words(label)
        match = re.search(r"\b(ON|OFF|STANDBY)$", key)
        if not match or "TOGGLE" in key or re.search(r"\b(?:ON|OFF)\W+(?:ON|OFF)\b", key):
            return "Toggle or unclear"
        states.add("on" if match[1] == "ON" else "off")
    return "Power on / off" if len(states) == 1 else "Toggle or unclear"


def by_function(profiles):
    """Index one room role. Retain every spelling and source for an exact frame."""
    frames = defaultdict(list)
    for profile, entries in profiles.items():
        for label, entry in entries.items():
            if "signal" in entry:
                signal = entry["signal"]
                identity = signal["carrier_hz"], tuple(signal["timings_us"])
                frames[identity].append((profile, label))

    groups = defaultdict(list)
    for matches in frames.values():
        labels = [label for _, label in matches]
        power = power_filter(labels) if any(group_for(k) == "Power" for k in labels) else None
        # Each distinct spelling remains findable, including an alias in another
        # section. Repeated copies of the same label/frame need only one result.
        seen = set()
        for profile, label in matches:
            if label in seen:
                continue
            seen.add(label)
            section = group_for(label)
            if power and (section == "Power" or re.fullmatch(r"Z\d+ (ON|OFF)", words(label))):
                section = power
            groups[section].append((label, profile, matches))

    for section in FILTERS:
        if section in groups:
            yield section, sorted(groups[section], key=lambda row: words(row[0]))
