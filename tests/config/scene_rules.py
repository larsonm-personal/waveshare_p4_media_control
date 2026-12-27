"""Exercise codec rules from JSON through generated defaults and the offline worker."""

import json
import subprocess
import sys
from copy import deepcopy
from pathlib import Path
from tempfile import TemporaryDirectory

tool, planner = sys.argv[1:]


def run(*args, ok=True):
    result = subprocess.run(args, check=False, capture_output=True, text=True, cwd=folder, timeout=5)
    assert (result.returncode == 0) == ok, (args, result.stdout, result.stderr)
    return result.stdout


def save(data):
    path.write_text(json.dumps(data), encoding="utf-8")


def rehearse(*scenes, ok=True):
    save(doc)
    return run(planner, "--config", path, *scenes, ok=ok)


with TemporaryDirectory() as tmp:
    folder = Path(tmp)
    path = folder / "wheel.json"
    doc = json.loads(run(tool, "defaults"))
    doc["properties"] = {
        "drc": {
            "set": {"device": "denon", "action": "compression"},
            "read": {"device": "denon", "field": "signal.compression"},
        }
    }
    doc["scene_worker"] = {"timeout_ms": 250, "max_attempts": 2}
    disc = doc["scenes"][0]
    del disc["audio"]["compression"]
    rule = {
        "when": "after_route",
        "if": {"device": "denon", "field": "signal.codec", "equals": "DTS-HD MA"},
        "then": [{"ensure": "drc", "value": "high"}],
        "else": [{"ensure": "receiver.compression", "value": "low"}],
        "unknown": "skip",
    }
    disc["rules"] = [rule]
    save(doc)
    assert json.loads(run(tool, "export", path)) == doc
    compiled = run(tool, "compile-dial", path)
    assert compiled.count("t.codecRule =") == 1 and 'CodecRule{"DTS-HD MA"' in compiled
    assert "UnknownCodec::skip" in compiled and "drc" in compiled

    current = rehearse("--goals", "disc", "disc")
    assert "observed DTS-HD MA  [match]  then -> compression High" in current
    waiting = rehearse("--goals", "shield", "disc")
    assert "observed unknown  [unknown]  wait for fresh codec" in waiting and "Request" not in waiting
    trace = rehearse("shield", "disc", "disc")
    assert trace.index("Denon input Blu-ray") < trace.index("then ->") < trace.index("Compression High")
    assert trace.count("Request") == 2 and trace.count("then ->") == 2

    for change in [
        {"when": "before"},
        {"if": rule["if"] | {"device": "player"}},
        {"if": rule["if"] | {"field": "main_zone.input"}},
        {"if": rule["if"] | {"equals": " "}},
        {"if": rule["if"] | {"equals": True}},
        {"if": rule["if"] | {"extra": "value"}},
        {"unknown": "else"},
        {"retry": True},
        {"then": [], "else": []},
        {"then": rule["then"] * 2},
        {"then": [{"ensure": "drc", "value": "loud"}]},
        {"then": [{"ensure": "drc", "value": 1}]},
        {"else": [{"ensure": "receiver.input", "value": "BD"}]},
        {"else": [{"ensure": "sub_a", "value": "off"}]},
        {"else": [{"ensure": "receiver.power", "value": "off"}]},
    ]:
        broken = deepcopy(doc)
        broken["scenes"][0]["rules"][0].update(change)
        save(broken)
        run(tool, "check", path, ok=False)
    for change in [
        {"rules": [rule, rule]},
        {"rules": [{k: v for k, v in rule.items() if k != "unknown"}]},
        {"audio": {"compression": "off"}},
        {"ensure": {"drc": "low"}},
        {"receiver": "off", "input": "", "audio": {}},
    ]:
        broken = deepcopy(doc)
        broken["scenes"][0].update(change)
        save(broken)
        run(tool, "check", path, ok=False)

    rule["if"]["equals"] = "Dolby Digital"
    trace = rehearse("shield", "disc")
    assert "else -> compression Low" in trace and "Request   Compression Low" in trace
    rule["else"] = []
    trace = rehearse("shield", "disc")
    assert "else -> no change" in trace and trace.count("Request") == 1
    rule["if"]["equals"] = "dts-hd  ma"
    rule["then"][0]["value"] = "auto"
    trace = rehearse("shield", "disc")
    assert "then -> compression Auto" in trace and "Compression unavailable" in trace
    assert trace.count("Request") == 1

    disc["playback"] = "none"
    trace = rehearse("shield", "disc")
    assert "Denon codec reading  [up to 250 ms]" in trace
    assert "unknown -> skip" in trace and "500 ms   Ready" in trace and trace.count("Request") == 1
    rule["unknown"] = "fail"
    trace = rehearse("shield", "disc", ok=False)
    assert "unknown -> fail" in trace and "500 ms   Stopped" in trace and trace.count("Request") == 1
