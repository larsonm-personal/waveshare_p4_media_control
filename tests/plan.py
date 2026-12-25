"""Black-box checks for the offline scene rehearsal, using only synthetic settings."""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


program, example = sys.argv[1], Path(sys.argv[2])


def preview(*args, code=0):
    result = subprocess.run([program, *args], cwd=example.parent, timeout=5,
                            capture_output=True, text=True)
    if result.returncode != code or "private-marker" in result.stdout + result.stderr:
        raise AssertionError((args, result.returncode, result.stdout, result.stderr))
    return [line.split(maxsplit=3) for line in result.stdout.splitlines() if " ms   " in line]


def requests(trace):
    return [(int(t), detail.split("  [")[0]) for t, _, tag, detail in trace if tag == "Request"]


normal = preview()
assert [name for _, name in requests(normal)] == [
    "Denon on", "TV on", "Denon input Media Player", "Plug A on", "Plug B on",
    "Plug A off", "Plug B off", "Denon off", "TV off"]
assert normal[-1][2] == "Ready"

# A two-second reply delay moves the start of the three-second shutdown lead.
slow = preview("--plug-b", "slow", "shield", "off")
times = {action: t for t, action in requests(slow)}
assert times["Denon off"] - times["Plug B off"] == 2000 + 3000

for fault, tries in (("lost", 0), ("stuck", 3)):
    blocked = preview("--plug-b", fault, "shield", "off", code=1)
    assert [name for _, name in requests(blocked)] == ["Plug A off"] + ["Plug B off"] * tries
    assert blocked[-2][2:] == ["Stopped", "Plug B timed out"]
    assert "Denon on" in blocked[-1][3] and "TV on" in blocked[-1][3]

with TemporaryDirectory() as tmp:
    path = Path(tmp) / "sample.json"
    doc = json.loads(example.read_text(encoding="utf8"))
    doc["denon"]["host"] = "private-marker.example"
    doc["demo"]["targets"]["shield"]["input"] = "private-marker"
    doc["demo"]["targets"]["shield"]["audio"] = {
        "mode": "stereo", "loudness": "off", "compression": "medium",
        "dynamic-eq": "off", "dynamic-volume": "light"}
    doc["subwoofers"] = {"on_delay_ms": 0, "off_lead_ms": 0}
    doc["scene_worker"] = {"max_attempts": 1, "timeout_ms": 125}
    path.write_text(json.dumps(doc), encoding="utf8")
    fast = preview("--config", path, "off", "shield")
    assert [name for _, name in requests(fast)][-5:] == [
        "Sound mode Stereo", "Loudness off", "Compression Medium",
        "Dynamic EQ off", "Dynamic Volume Light"]
    assert fast[-1][2] == "Ready"

    doc["scene_worker"]["max_attempts"] = 0
    path.write_text(json.dumps(doc), encoding="utf8")
    assert not preview("--config", path, code=2)
