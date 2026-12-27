"""Compile and compare named scene goals without opening a device connection."""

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
    assert "private-marker" not in result.stdout + result.stderr
    return result.stdout


def write(section, data):
    (folder / (section + ".jsonc")).write_text("// public settings\n" + json.dumps(data), encoding="utf-8")


def binding(action, field):
    return {"set": {"device": "denon", "action": action}, "read": {"device": "denon", "field": field}}


def outlet(write_to, read_from):
    return {
        "set": {"device": "home_assistant", "action": "switch", "target": write_to},
        "read": {"device": "home_assistant", "field": "state", "target": read_from},
    }


with TemporaryDirectory() as tmp:
    folder = Path(tmp)
    path = folder / "wheel.json"
    doc = json.loads(run(tool, "defaults"))
    doc["properties"] = {
        "source": binding("input", "main_zone.input"),
        "drc": binding("compression", "signal.compression"),
        "front": outlet("sub_a", "sub_a"),
    }
    for group in doc["subscenes"].values():
        group["set"]["front"] = group["set"].pop("sub_a")
    movie = doc["scenes"][1]
    night = deepcopy(movie)
    night.update(id="night", label="Late night", ensure={"source": "MPLAY", "drc": "high"})
    del night["input"], night["audio"]["compression"]
    doc["scenes"] = [movie, night, doc["scenes"][0]]
    path.write_text(json.dumps(doc), encoding="utf-8")
    assert json.loads(run(tool, "export", path)) == doc
    compiled = run(tool, "compile-dial", path)
    assert compiled.count('t.equipment.input = "Media Player"') == 2
    assert 'denon::parseSetting("compression", "high")' in compiled
    assert "ensure" in compiled  # The on-dial draft must retain its references.
    run(tool, "switches", path)
    typo = deepcopy(doc)
    typo["receiver_gaurd"] = typo.pop("receiver_guard")
    path.write_text(json.dumps(typo), encoding="utf-8")
    run(tool, "compile-dial", path, ok=False)
    path.write_text(json.dumps(doc), encoding="utf-8")
    parts = deepcopy(doc)
    pages = parts.pop("pages")
    (folder / "pages").mkdir()
    for menu in pages.pop("menus"):
        write("pages/menu_" + menu["source"], menu)
    for name, page in pages.items():
        write("pages/" + name, page)
    for key in ("scenes", "display"):
        write(key, parts.pop(key))
    write("room", parts)
    write("home_assistant", "private-marker")
    before = {f: f.read_bytes() for f in folder.rglob("*") if f.is_file()}
    report = run(planner, "--config", folder, "--goals", "shield", "shield", "night", "disc")
    assert "Shield [shield]" in report and "Late night [night]" in report
    assert report.count("receiver.input  expected Media Player  observed Media Player  [match]") == 2
    assert "receiver.compression  expected Off  observed Off  [match]" in report
    assert "receiver.compression  expected High  observed Off  [different]" in report
    assert "receiver.compression  expected Medium  observed unknown" in report
    assert "Request" not in report and "No commands" in report
    missing = run(planner, "--config", path, "--goals", "--switch", "sub_b", "lost", "shield", "night")
    assert "sub_a  expected on  observed on  [match]" in missing
    assert "sub_b  expected on  observed unknown  [unknown]" in missing
    trace = run(planner, "--config", folder, "shield", "shield", "night", "night")
    assert trace.count("Request") == 1 and "Compression High" in trace
    assert {f: f.read_bytes() for f in folder.rglob("*") if f.is_file()} == before

    # The first argument supplies the observed port. Changing scenes never
    # changes that simulated observation to make a goal pass.
    ports = deepcopy(doc)
    ports["scenes"][0]["ensure"] = {"tv.input": "HDMI2"}
    ports["scenes"][1]["ensure"]["tv.input"] = "HDMI3"
    path.write_text(json.dumps(ports), encoding="utf-8")
    assert json.loads(run(tool, "export", path)) == ports
    assert 't.equipment.tvInput = "HDMI3"' in run(tool, "compile-dial", path)
    preview = run(planner, "--config", path, "--goals", "shield", "shield", "night")
    assert "tv.input  expected HDMI2  observed HDMI2  [match]" in preview
    assert "tv.input  expected HDMI3  observed HDMI2  [different]" in preview
    assert "receiver.compression  expected High  observed unknown" in preview
    unknown = run(planner, "--config", path, "--goals", "disc", "night")
    assert "tv.input  expected HDMI3  observed unknown  [unknown]" in unknown
    assert "wait only" in unknown
    mismatch = run(planner, "--config", path, "shield", "night", ok=False)
    assert "TV input differs. Waiting for HDMI3" in mismatch and "Request" not in mismatch

    for key, bad in [
        ("source", binding("input", "signal.compression")),
        ("drc", binding("compression", "main_zone.input")),
        ("drc", binding("compression", "signal.compression") | {"url": "private-marker"}),
        ("front", outlet("sub_a", "sub_b")),
        ("front", outlet("missing", "missing")),
        ("sub_a", outlet("sub_b", "sub_b")),
        ("receiver.input", binding("compression", "signal.compression")),
        ("tv.input", binding("input", "main_zone.input")),
    ]:
        broken = deepcopy(doc)
        broken["properties"][key] = bad
        path.write_text(json.dumps(broken), encoding="utf-8")
        run(tool, "check", path, ok=False)
        run(planner, "--config", path, "--goals", ok=False)

    for change in [
        {"input": "BD"},
        {"audio": {"compression": "low"}},
        {"ensure": {"drc": "maximum"}},
        {"ensure": {"source": "private-marker"}},
        {"ensure": {"front": "off"}},
        {"ensure": {"unknown": "on"}},
        {"ensure": {"tv.input": ""}},
        {"ensure": {"tv.input": "Living room"}},
        {"ensure": {"tv.input": "h" * 65}},
        {"ensure": {"tv.input": 3}},
        {"ensure": {"tv.input": "HDMI3"}, "tv": "off"},
        {"ensure": {"source": "BD", "receiver.input": "BD"}},
        {"ensure": {}},
        {"ensure": []},
        {"receiver": "leave"},
        {"before": ["audio_on"]},
    ]:
        broken = deepcopy(doc)
        broken["scenes"][1].update(change)
        path.write_text(json.dumps(broken), encoding="utf-8")
        run(tool, "check", path, ok=False)
    doc["subscenes"]["audio_on"]["set"]["sub_a"] = "off"
    path.write_text(json.dumps(doc), encoding="utf-8")
    run(tool, "check", path, ok=False)
