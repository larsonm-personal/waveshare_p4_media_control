"""Exercise the read-only switch compiler with public, synthetic rooms."""

import json
import subprocess
import sys
from copy import deepcopy
from pathlib import Path
from tempfile import TemporaryDirectory

tool, source = sys.argv[1:]
example = json.loads(Path(source).read_bytes())


def preview(doc, *options, error=None):
    text = doc if isinstance(doc, str) else json.dumps(doc)
    candidate.write_text(text, encoding="utf-8")
    result = subprocess.run(
        [tool, "switches", candidate, *options],
        check=False,
        cwd=folder,
        capture_output=True,
        text=True,
        timeout=5,
    )
    assert "private-" not in result.stdout + result.stderr
    if error is not None:
        assert result.returncode != 0 and not result.stdout, result.stdout
        assert error in result.stderr, (error, result.stderr)
    else:
        assert result.returncode == 0, result.stderr
    return result.stdout


def invalid(path, value, message):
    doc = deepcopy(example)
    obj = doc
    for key in path[:-1]:
        obj = obj[key]
    obj[path[-1]] = value
    preview(doc, error=message)


with TemporaryDirectory() as work:
    folder = Path(work)
    candidate = folder / "plan.json"
    local = folder / "config.local.json"
    local.write_text("private-unreadable", encoding="utf-8")

    output = preview(example)
    assert output.count("(lamp) off / optional") == 1
    assert output.count("receiver on for 3000 ms") == 10  # four scenes plus the new-scene template
    assert "Receiver guard / 3000 ms off before standby" in output
    # The proposal contains no built-in household bindings. Ignore any private overlay.
    private = deepcopy(example)
    private["home_assistant"] = {"switches": {"sub_a": {"entity_id": "switch.private-house"}}}
    private["scenes"][0]["input"] = "private-route"
    assert preview(private) == output
    assert preview(private, "--json") == preview(example, "--json")
    preview(example, "--save", error="puck_config switches")

    # Variables are public names. Changing the name and all references keeps the same plan.
    renamed = json.dumps(example).replace('"audio_on"', '"listen"').replace('"audio_off"', '"quiet"')
    assert preview(renamed) == output

    bare = {"version": 4, "scenes": [{"id": "read", "label": "Read", "receiver": "leave"}]}
    assert "0 Home Assistant switches" in preview(bare)
    lamp = deepcopy(bare)
    lamp["switches"] = {"lamp": example["switches"]["lamp"]}
    lamp["subscenes"] = {"dark": {"label": "Dark", "set": {"lamp": "off"}}}
    lamp["scenes"][0]["before"] = ["dark"]
    assert "(lamp) off / required" in preview(lamp)
    lamp["all_off"] = {"after_route": ["dark"]}
    assert preview(lamp).count("(lamp) off / required") == 2
    invalid(["all_off", "after_route"], ["audio_on"], "requires receiver on")
    two = deepcopy(example)
    del two["switches"]["lamp"], two["subscenes"]["lamp_off"], two["scenes"][0]["before"]
    assert "(lamp)" not in preview(two)

    # Requests merge in first-use order. A second mention cannot weaken the first.
    merged = deepcopy(two)
    merged["subscenes"]["extra"] = {
        "label": "Extra",
        "set": {"sub_b": "on"},
        "required": False,
        "receiver_on_ms": 5000,
    }
    merged["scenes"][0]["after_route"] = ["extra", "audio_on", "audio_on"]
    merged["scenes"][1]["after_route"] = ["audio_on", "extra"]
    merged["scenes"][2]["before"] = ["audio_off"]
    del merged["scenes"][2]["after_route"]  # the template applies only when creating a scene
    report = preview(merged)
    disc = report.split("Blu-ray (disc)")[1].split("Shield (shield)")[0]
    assert disc.index("(sub_b)") < disc.index("(sub_a)") and disc.count("(sub_b)") == 1
    assert report.count("(sub_b) on / required / receiver on for 5000 ms") == 2
    quiet = report.split("Roku (roku)")[1].split("Phone (phone)")[0]
    assert "(sub_a) off" in quiet and "(sub_b) off" in quiet and "After route" not in quiet

    invalid(["version"], 3, "version 4")
    typo = deepcopy(example)
    typo["receiver_gaurd"] = typo.pop("receiver_guard")
    preview(typo, error="Unknown field")
    preview({**example, "private-mistake": {"value": "private-value" * 2000}}, error="Unknown field")
    # The private overlay must never consume the public Rust input budget.
    private["home_assistant"]["token"] = "private-token" * 3000
    assert preview(private) == output
    invalid(["switches", "sub_a", "feedback"], "accepted", "feedback")
    invalid(["switches", "lamp", "entity_id"], "switch.example", "Unknown field")
    invalid(["subscenes", "audio_on", "set"], {}, "empty set")
    invalid(["subscenes", "unused"], {"label": "Bad", "set": {"ghost": "on"}}, "Unknown switch")
    invalid(["subscenes", "audio_on", "set", "sub_a"], "toggle", "on or off")
    invalid(["subscenes", "audio_on", "before"], ["lamp_off"], "Unknown field")
    invalid(["subscenes", "audio_on", "receiver_on_ms"], -1, "receiver_on_ms")
    invalid(["subscenes", "audio_off", "required"], 1, "required")
    invalid(["receiver_guard", "off_lead_ms"], 60001, "off_lead_ms")
    invalid(["receiver_guard", "off_lead_ms"], 2**64 - 1, "off_lead_ms")
    invalid(["receiver_guard", "before_power_change"], "audio_on", "required off")
    invalid(["subscenes", "audio_off", "required"], False, "required off")
    invalid(["all_off", "before"], ["lamp_off"], "Missing required off")
    invalid(["new_scene_defaults", "after_route"], ["missing"], "Unknown sub-scene")
    invalid(["scenes", 0, "after_route"], ["audio_on", "audio_off"], "Conflicting states")
    invalid(["scenes", 0, "id"], "off", "reserved scene")
    invalid(["scenes", 0, "before"], ["audio_on"], "requires after_route")
    invalid(["scenes", 0, "after_route"], ["bad"], "Unknown sub-scene")
    duplicate = json.dumps(example).replace('"sub_a": "on"', '"sub_a": "off", "sub_a": "on"')
    preview(duplicate, "--json", error="Duplicate JSON key")

    # Neither an alternate group name nor an omitted delay bypasses a guard.
    unsafe = deepcopy(example)
    unsafe["subscenes"]["shortcut"] = {"label": "Shortcut", "set": {"sub_b": "on"}}
    unsafe["scenes"][0]["before"] = ["shortcut"]
    preview(unsafe, error="Guarded switch sub_b")
    unsafe["scenes"][0].update(before=["audio_off"], after_route=["shortcut"], receiver="off")
    preview(unsafe, error="requires receiver on")
    assert local.read_text(encoding="utf-8") == "private-unreadable"
    assert set(folder.iterdir()) == {candidate, local}
