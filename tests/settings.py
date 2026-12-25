"""Exercise the compiled scene editor using only temporary files and mock values."""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


tool, plan, example = sys.argv[1:]
template = Path(example).read_text(encoding="utf-8")


def run(*args, ok=True):
    result = subprocess.run([tool, *args], cwd=folder, capture_output=True, text=True, timeout=5)
    if (result.returncode == 0) != ok:
        raise AssertionError((args, result.stdout, result.stderr))
    assert "private-" not in result.stdout + result.stderr
    return result.stdout


with TemporaryDirectory() as tmp:
    folder = Path(tmp)
    active = folder / "config.local.json"
    previous = folder / "config.previous.local.json"
    proposed = folder / "new.json"
    # An observer can start with a connection and no demo section at all.
    connection = {"denon": {"host": "private-denon", "model": "AVR-X3900H"}}
    active.write_text(json.dumps(connection), encoding="utf-8")
    proposed.write_text(template, encoding="utf-8")
    run("apply", proposed, "--save")
    initialized = json.loads(active.read_bytes())
    assert initialized["denon"] == connection["denon"] and "demo" in initialized
    assert "home_assistant" not in initialized and not previous.exists()
    run("restore", "--save", ok=False)

    original = json.loads(template)
    original["denon"]["host"] = "private-denon"
    original["home_assistant"]["origin"] = "https://private-server"
    original["display"]["note"] = "private-note"
    for key in ("disc", "shield"):
        original["demo"]["targets"][key]["input"] = "private-input"
    active.write_text(json.dumps(original), encoding="utf-8")
    start = active.read_bytes()
    run("check")

    # Preserve a shared route in the exported file without exposing its name.
    public = json.loads(run("export"))
    assert "home_assistant" not in public and "denon" not in public
    targets = public["demo"]["targets"]
    assert targets["disc"]["input"] == targets["shield"]["input"]
    proposed.write_text(json.dumps(public), encoding="utf-8")
    subprocess.run([plan, "--config", proposed, "off", "shield", "off"], cwd=folder,
                   timeout=5, check=True, capture_output=True)

    changes = json.loads(template)
    changes["denon"]["host"] = "private-other"
    changes["enabled"] = True
    changes["display"]["dark_after_seconds"] = 80
    del changes["demo"]["targets"]["phone"]["audio"]
    proposed.write_text(json.dumps(changes), encoding="utf-8")
    assert "/display/dark_after_seconds" in run("apply", proposed)
    assert active.read_bytes() == start and not previous.exists()

    # An interrupted write cannot replace the active file or the recovery copy.
    blocked = folder / "config.local.json.tmp"
    blocked.mkdir()
    run("apply", proposed, "--save", ok=False)
    assert active.read_bytes() == start and not previous.exists()
    blocked.rmdir()
    run("apply", proposed, "--save")
    saved = json.loads(active.read_bytes())
    assert saved["denon"] == original["denon"] and "enabled" not in saved
    assert saved["display"] == {"note": "private-note", "dark_after_seconds": 80,
                                "deep_sleep_after_minutes": 240}
    assert "audio" not in saved["demo"]["targets"]["phone"]
    backup = previous.read_bytes()
    assert "denon" not in json.loads(backup) and "home_assistant" not in json.loads(backup)
    assert "No scene changes" in run("apply", proposed, "--save")
    assert previous.read_bytes() == backup

    changes["scene_worker"]["timeout_ms"] = 0
    proposed.write_text(json.dumps(changes), encoding="utf-8")
    run("apply", proposed, "--save", ok=False)
    assert json.loads(active.read_bytes()) == saved and previous.read_bytes() == backup

    # Repair a bad manual edit while retaining a later observer configuration.
    saved["home_assistant"]["lg"] = "media_player.private-later"
    saved["scene_worker"]["timeout_ms"] = 0
    active.write_text(json.dumps(saved), encoding="utf-8")
    run("restore")
    assert json.loads(active.read_bytes()) == saved
    run("restore", "--save")
    restored = json.loads(active.read_bytes())
    assert restored["home_assistant"] == saved["home_assistant"]
    assert restored["demo"] == original["demo"] and restored["scene_worker"] == original["scene_worker"]

    old = json.loads(template)
    old["version"] = 1
    old.pop("scene_worker")
    old["demo"] = {"initial_scene": "phone", "inputs": {
        "disc": "BD", "shield": "MPLAY", "phone": "BT", "roku": "SAT/CBL"}}
    active.write_text(json.dumps(old), encoding="utf-8")
    assert "/version" in run("apply", active)
    run("apply", active, "--save")
    upgraded = json.loads(active.read_bytes())
    assert upgraded["version"] == 2 and "inputs" not in upgraded["demo"]
    assert upgraded["demo"]["targets"]["phone"]["tv"] == "off"
    assert upgraded["demo"]["targets"]["shield"]["input"] == "Media Player"
    assert upgraded["scene_worker"]["max_attempts"] == 3
