"""Black-box checks for the offline scene rehearsal, using only synthetic settings."""

import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

program, example = sys.argv[1], Path(sys.argv[2])


def preview(*args, code=0):
    result = subprocess.run(
        [program, *args], check=False, cwd=example.parent, timeout=5, capture_output=True, text=True
    )
    if result.returncode != code or "private-marker" in result.stdout + result.stderr:
        raise AssertionError((args, result.returncode, result.stdout, result.stderr))
    return [line.split(maxsplit=3) for line in result.stdout.splitlines() if " ms   " in line]


def requests(trace):
    return [(int(t), detail.split("  [")[0]) for t, _, tag, detail in trace if tag == "Request"]


normal = preview()
assert [name for _, name in requests(normal)] == [
    "Denon on",
    "TV on",
    "Denon input Media Player",
    "Plug A on",
    "Plug B on",
    "Plug A off",
    "Plug B off",
    "Denon off",
    "TV off",
]
assert normal[-1][2] == "Ready"

# TV standby takes the receiver down in this simulation. The explicit
# requests should be distinct from power changes observed over HDMI.
linked = preview("--tv-link", "standby", "shield", "phone")
assert requests(linked) == [
    (125, "Plug A off"),
    (250, "Plug B off"),
    (3375, "TV off"),
    (3500, "Denon on"),
    (3625, "Denon input Bluetooth"),
    (6625, "Plug A on"),
    (6750, "Plug B on"),
    (6875, "Sound mode Stereo"),
]
assert ["3500", "ms", "Effect", "Denon off with TV power change"] in linked
assert "Denon on (Bluetooth)   TV off" in linked[-1][3]

wake = preview("--tv-link", "both", "off", "shield", "off")
assert [action for _, action in requests(wake)] == [
    "TV on",
    "Denon input Media Player",
    "Plug A on",
    "Plug B on",
    "Plug A off",
    "Plug B off",
    "Denon off",
    "TV off",
]
assert [row for row in wake if row[2] == "Effect"] == [
    ["250", "ms", "Effect", "Denon on with TV power change"]
]
assert not preview("--tv-link", "typo", "shield", "phone", code=2)

# A replacement at the lead deadline cancels TV standby. Once the TV
# has accepted it, wait and recover the intended source without toggles.
for delay, changes in [("3250", []), ("3300", ["TV off", "TV on", "Denon on"])]:
    back = preview("--tv-link", "standby", "--interrupt-ms", delay, "shield", "phone", "shield")
    assert [cmd for _, cmd in requests(back)] == [
        "Plug A off",
        "Plug B off",
        *changes,
        "Plug A on",
        "Plug B on",
    ]
    assert "Denon on (Media Player)   TV on" in back[-1][3]

# A late input write is observed before the worker restores the last selection.
switched = preview("--interrupt-ms", "250", "shield", "roku", "shield")
assert requests(switched) == [(125, "Denon input CBL/SAT"), (875, "Denon input Media Player")]
assert ["375", "ms", "Interrupt", "Roku"] in switched
assert [int(t) for t, _, event, _ in switched if event == "Ready"] == [0, 1000]
assert "Media Player" in switched[-1][3]

# Even a late off reply must be accounted for before reporting both plugs on.
cancelled = preview("--plug-b", "slow", "--interrupt-ms", "250", "shield", "off", "shield")
assert [detail for _, detail in requests(cancelled)] == ["Plug A off", "Plug B off", "Plug A on", "Plug B on"]
assert cancelled[-1][2] == "Ready" and "Plug B on" in cancelled[-1][3]
# On the exact standby deadline, the replacement wins before the old goal polls.
deadline = preview("--interrupt-ms", "3250", "shield", "off", "shield")
assert ["3375", "ms", "Interrupt", "Off"] in deadline
assert [detail for _, detail in requests(deadline)] == ["Plug A off", "Plug B off", "Plug A on", "Plug B on"]
assert not preview("--interrupt-ms", "250", "shield", "off", code=2)
assert not preview("--interrupt-ms", "-5", "shield", "off", "shield", code=2)

# A two-second reply delay moves the start of the three-second shutdown lead.
slow = preview("--plug-b", "slow", "shield", "off")
times = {action: t for t, action in requests(slow)}
assert times["Denon off"] - times["Plug B off"] == 2000 + 3000

for fault, tries in (("lost", 0), ("stuck", 3)):
    blocked = preview("--plug-b", fault, "shield", "off", code=1)
    assert [name for _, name in requests(blocked)] == ["Plug A off"] + ["Plug B off"] * tries
    assert blocked[-2][2:] == ["Stopped", "Plug B timed out"]
    assert "Denon on" in blocked[-1][3] and "TV on" in blocked[-1][3]

    linked = preview("--tv-link", "standby", "--plug-b", fault, "shield", "phone", code=1)
    assert requests(linked) == requests(blocked)
    assert "Denon on" in linked[-1][3] and "TV on" in linked[-1][3]

with TemporaryDirectory() as tmp:
    path = Path(tmp) / "sample.json"
    doc = json.loads(example.read_text(encoding="utf8"))
    doc["denon"]["host"] = "private-marker.example"
    doc["scenes"][1]["input"] = "private-marker"
    doc["scenes"][1]["audio"] = {
        "mode": "stereo",
        "loudness": "off",
        "compression": "medium",
        "dynamic-eq": "off",
        "dynamic-volume": "light",
    }
    doc["receiver_guard"]["off_lead_ms"] = 0
    doc["subscenes"]["audio_on"]["receiver_on_ms"] = 0
    doc["scene_worker"] = {"max_attempts": 1, "timeout_ms": 125}
    path.write_text(json.dumps(doc), encoding="utf8")
    fast = preview("--config", path, "off", "shield")
    # On Dolby, switching Loudness Management off makes the retained DRC
    # value unusable. The other settings must still run, even with one try.
    assert [name for _, name in requests(fast) if name.startswith("Compression")] == []
    assert [name for _, name in requests(fast)][-4:] == [
        "Sound mode Stereo",
        "Loudness off",
        "Dynamic EQ off",
        "Dynamic Volume Light",
    ]
    assert fast[-2][2:] == ["Skipped", "Compression unavailable"]
    assert fast[-1][2] == "Ready"

    doc["scenes"][1]["audio"]["loudness"] = "on"
    path.write_text(json.dumps(doc), encoding="utf8")
    allowed = preview("--config", path, "off", "shield")
    assert [name for _, name in requests(allowed)][-4:] == [
        "Sound mode Stereo",
        "Compression Medium",
        "Dynamic EQ off",
        "Dynamic Volume Light",
    ]
    assert allowed[-1][2] == "Ready"

    # Two tiles can address one player while choosing different equipment states.
    movie = {
        **doc["scenes"][1],
        "id": "movie",
        "label": "Cinema",
        "input": "MPLAY",
        "audio": {"mode": "auto", "compression": "off"},
    }
    night = {
        **movie,
        "id": "late-night",
        "label": "Late night",
        "before": ["audio_off"],
        "tv": "leave",
        "audio": {"compression": "high"},
    }
    del night["after_route"]
    doc["scenes"] = [night, movie]
    doc["demo"]["initial_scene"] = "movie"
    path.write_text(json.dumps(doc), encoding="utf8")
    custom = preview("--config", path, "movie", "late-night")
    assert [cmd for _, cmd in requests(custom)] == ["Plug A off", "Plug B off", "Compression High"]
    assert custom[0][3] == "Cinema" and custom[2][3] == "Late night"
    assert "Denon on (Media Player)   TV on" in custom[-1][3]
    assert preview("--config", path)[2][3] == "Cinema"
    assert not preview("--config", path, "off", "shield", code=2)

    doc["scene_worker"]["max_attempts"] = 0
    path.write_text(json.dumps(doc), encoding="utf8")
    assert not preview("--config", path, code=2)


# Rehearse the version 4 proposal through the same worker, including HDMI-CEC.
switches = example.parent / "docs" / "examples" / "switch-scenes.proposal.json"


def rehearse(*args, code=0):
    return preview("--config", switches, *args, code=code)


ids = ["off", "disc", "shield", "roku", "phone"]
for mode in ([], ["--tv-link", "standby"], ["--tv-link", "both"]):
    for start in ids:
        for end in ids:
            trace = rehearse(*mode, start, end)
            assert trace[-1][2] == "Ready", (mode, start, end, trace)
            power = "off" if end == "off" else "on"
            assert all(f"Subwoofer {slot} {power}" in trace[-1][3] for slot in "AB")

lamp = rehearse("--switch", "lamp", "on", "shield", "disc")
assert requests(lamp)[:2] == [(125, "Reading lamp off"), (250, "Denon input Blu-ray")]
stuck = rehearse("--switch", "lamp", "stuck", "shield", "disc", "off")
assert requests(stuck)[:3] == [(ms, "Reading lamp off") for ms in (125, 4125, 8125)]
assert [row[2] for row in stuck].count("Skipped") == 1
assert "Reading lamp on" in stuck[-1][3] and "Denon off" in stuck[-1][3]
for slot in ("sub_a", "sub_b"):
    frozen = rehearse("--switch", slot, "stale", "shield", "off", code=1)
    label = f"Subwoofer {slot[-1].upper()}"
    assert [row[3] for row in frozen if "reading stale" in row[3]] == [
        f"{label} reading stale  [2/3]",
        f"{label} reading stale  [3/3]",
    ]
    assert frozen[-2][2:] == ["Stopped", f"{label} timed out"]
    assert all(name not in ("TV off", "Denon off") for _, name in requests(frozen))
for slot in ("sub_a", "sub_b"):
    fault = rehearse("--switch", slot, "lost", "--tv-link", "standby", "shield", "phone", code=1)
    assert fault[-2][2:] == ["Stopped", f"Subwoofer {slot[-1].upper()} timed out"]
    assert all(name not in ("TV off", "Denon off") for _, name in requests(fault))
    assert "Denon on (Media Player)" in fault[-1][3]
assert not rehearse("--switch", "absent", "on", "shield", "disc", code=2)
for options in (
    ["--switch", "sub_b", "slow", "--interrupt-ms", "250"],
    ["--interrupt-ms", "1750"],
    ["--interrupt-ms", "3250"],
):
    back = rehearse(*options, "shield", "off", "shield")
    assert [name for _, name in requests(back)] == [
        "Subwoofer A off",
        "Subwoofer B off",
        "Subwoofer A on",
        "Subwoofer B on",
    ]
    assert back[-1][2] == "Ready"

with TemporaryDirectory() as tmp:
    path = Path(tmp) / "no-switches.json"
    bare = json.loads(switches.read_bytes())
    for key in ("switches", "subscenes", "all_off", "new_scene_defaults", "receiver_guard"):
        del bare[key]
    for scene in bare["scenes"]:
        scene.pop("before", None)
        scene.pop("after_route", None)
    path.write_text(json.dumps(bare), encoding="utf8")
    assert requests(preview("--config", path, "shield", "off")) == [(125, "Denon off"), (250, "TV off")]
