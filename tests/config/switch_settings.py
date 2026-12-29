"""Round trips through the real editor and firmware generator. No live connections."""

import json
import subprocess
import sys
from copy import deepcopy
from pathlib import Path
from tempfile import TemporaryDirectory

tool, example = sys.argv[1:]


def run(*args, ok=True):
    result = subprocess.run([tool, *args], check=False, cwd=folder, capture_output=True, text=True, timeout=5)
    assert (result.returncode == 0) == ok, (args, result.stdout, result.stderr)
    assert "private-" not in result.stdout + result.stderr
    return result.stdout


def save(path, value):
    path.write_text(json.dumps(value), encoding="utf-8")


with TemporaryDirectory() as tmp:
    folder = Path(tmp)
    active = folder / "config.local.json"
    backup = folder / "config.previous.local.json"
    candidate = folder / "candidate.json"
    factory = json.loads(run("defaults"))
    links = {
        "switches": {
            "sub_a": {"entity_id": "switch.private-first"},
            "sub_b": {"entity_id": "switch.private-second"},
        }
    }
    connection = {"home_assistant": links}
    save(active, connection)
    assert json.loads(run("export")) == factory
    assert json.loads(active.read_bytes()) == connection

    # An unbound lamp is usable in the simulator. An imported connection or
    # link cannot replace the local one, even when the switch IDs match.
    proposal = json.loads(Path(example).read_bytes())
    proposal["home_assistant"] = {"switches": {"sub_a": {"entity_id": "switch.private-foreign"}}}
    save(candidate, proposal)
    run("check", candidate)
    run("apply", candidate)
    assert json.loads(active.read_bytes()) == connection and not backup.exists()
    run("apply", candidate, "--save")
    assert json.loads(active.read_bytes())["home_assistant"] == links and not backup.exists()
    custom = json.loads(run("export"))
    for key in ("switches", "subscenes", "receiver_guard", "new_scene_defaults", "all_off", "scenes"):
        assert custom[key] == proposal[key]
    assert "home_assistant" not in custom
    assert "No scene changes" in run("apply", candidate, "--save")

    # Removed groups and an absent guard must not retain old entries.
    minimal = deepcopy(factory)
    for key in ("receiver_guard", "new_scene_defaults", "all_off", "switches", "subscenes"):
        del minimal[key]
    for item in minimal["scenes"]:
        del item["after_route"]
    save(candidate, minimal)
    run("apply", candidate, "--save")
    assert json.loads(active.read_bytes()) == {**minimal, "home_assistant": links}
    assert json.loads(backup.read_bytes()) == custom
    run("restore", "--save")
    assert json.loads(active.read_bytes()) == {**custom, "home_assistant": links}
    run("restore-defaults", "--save")
    assert json.loads(active.read_bytes()) == {**factory, "home_assistant": links}
    assert json.loads(backup.read_bytes()) == custom
    run("restore", "--save")
    assert json.loads(run("export")) == custom

    # Reject mixtures of old and new fields before writing either file.
    mixed = deepcopy(factory)
    mixed["subwoofers"] = {"on_delay_ms": 0, "off_lead_ms": 0}
    for version in (3, 4):
        mixed["version"] = version
        save(candidate, mixed)
        run("apply", candidate, "--save", ok=False)

    typo = deepcopy(proposal)
    typo["receiver_gaurd"] = typo.pop("receiver_guard")
    save(candidate, typo)
    run("check", candidate, ok=False)

    # A valid switch ID can be the same word as a scene field.
    renamed = json.dumps(custom).replace('"lamp"', '"input"')
    candidate.write_text(renamed, encoding="utf-8")
    assert "/switches/input" in run("apply", candidate)
    duplicate = renamed.replace('"sub_a": "on"', '"sub_a": "off", "sub_a": "on"')
    candidate.write_text(duplicate, encoding="utf-8")
    run("check", candidate, ok=False)
    run("apply", candidate, "--save", ok=False)
    assert json.loads(run("export")) == custom and json.loads(backup.read_bytes()) == custom

    # Compile from the public files even with an unreadable local config.
    active.write_text("private-unreadable", encoding="utf-8")
    room = deepcopy(custom)
    pages = room.pop("pages")
    (folder / "pages").mkdir()
    for menu in pages.pop("menus"):
        pages["menu_" + menu["source"]] = menu
    for name, page in pages.items():
        save(folder / "pages" / (name + ".json"), page)
    for section in ("display", "scenes"):
        save(folder / (section + ".json"), room.pop(section))
    room["home_assistant"] = links
    save(folder / "room.json", room)
    generated = run("compile-dial", folder)
    assert '"lamp","Reading lamp"' in generated and '"lamp_off","Lamp off"' in generated
    assert "factoryPlan()" in generated and "d.initial = 1;" in generated
    assert "switch.private" not in generated and "entity_id" not in generated
    # Preview the same wheel as one file. The local config is still unreadable.
    save(candidate, {**custom, "home_assistant": links})
    assert run("compile-dial", candidate) == generated
    # Source files and drive files have the same byte budget, including
    # trailing whitespace. A private field cannot replace a public section.
    part = folder / "pages" / "network.json"
    network = part.read_bytes()
    part.write_bytes(network.ljust(8192, b" "))
    assert run("compile-dial", folder) == generated
    part.write_bytes(network.ljust(8193, b" "))
    assert not run("compile-dial", folder, ok=False)
    part.write_bytes(b'{"a":1,"\\u0061":2}')
    assert not run("compile-dial", folder, ok=False)
    part.write_bytes(network)
    for key, value in (("display", factory["display"]), ("wifi", {"password": "private-token"})):
        save(folder / "room.json", {**room, key: value})
        assert not run("compile-dial", folder, ok=False)
    save(folder / "room.json", room)
    save(candidate, typo)
    assert not run("compile-dial", candidate, ok=False)

    buttons = deepcopy(factory)
    ring = buttons["pages"]["home"]
    ring["right"] = {"device": "denon", "action": "compression", "value": "medium"}
    ring["left"] = dict(ring["right"], value="off", label="Movie")
    save(candidate, buttons)
    preview = run("compile-dial", candidate)
    assert "d.setHomeButton(1," in preview and "d.setHomeButton(3," in preview
    assert '"Movie"' in preview
    ring["right"]["action"] = "compresson"
    save(candidate, buttons)
    assert not run("compile-dial", candidate, ok=False)

    # A public key is identifiable offline. A learned frame contributes
    # only its dial label, even when the input file contains the recording.
    ir = deepcopy(factory)
    home = ir["pages"]["home"]
    home["left"] = {
        "label": "Menu",
        "ir": {
            "database": "OpenInfrared",
            "revision": "a" * 40,
            "profile": "DVD/Test/One",
            "button": "TOP MENU",
        },
    }
    home["top"] = {"label": "Sample", "ir": {"carrier_hz": 38123, "timings_us": [7319, -8319, 500]}}
    save(candidate, ir)
    preview = run("compile-dial", candidate)
    assert 'ir_button::Button{"Menu", ir_button::CatalogKey{' in preview
    assert '"DVD/Test/One", "TOP MENU"' in preview and "a" * 40 in preview
    assert '"Sample"' in preview and all(value not in preview for value in ("38123", "7319", "8319"))
    home["top"]["ir"]["timings_us"][1] = 8319
    save(candidate, ir)
    assert not run("compile-dial", candidate, ok=False)

    room["receiver_guard"]["before_power_change"] = "lamp_off"
    save(folder / "room.json", room)
    assert not run("compile-dial", folder, ok=False)
    room["receiver_guard"]["before_power_change"] = "audio_off"
    save(folder / "room.json", room)
    bad = deepcopy(factory["display"])
    bad["theme"]["fonts"]["readout"] = 47
    save(folder / "display.json", bad)
    assert not run("compile-dial", folder, ok=False)
