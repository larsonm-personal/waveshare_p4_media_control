"""The link inspector reads only public roles and private assignments. No network."""

import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

tool, sample = sys.argv[1:]
room = json.loads(Path(sample).read_bytes())


def inspect(*args, valid=True):
    original = local.read_bytes() if local.exists() else None
    result = subprocess.run(
        [tool, "links", *args], check=False, cwd=folder, capture_output=True, text=True, timeout=5
    )
    assert result.returncode == (0 if valid else 1), (args, result.returncode)
    for private in ("switch.", "private_", "private-host"):
        assert private not in result.stdout + result.stderr
    assert (local.read_bytes() if local.exists() else None) == original
    return result.stdout


def save(ha, wheel=None):
    local.write_text(json.dumps({**(wheel or {}), "home_assistant": ha}), encoding="utf8")


with TemporaryDirectory() as tmp:
    folder = Path(tmp)
    local = folder / "config.local.json"
    assert inspect().count("Unlinked") == 2 and not local.exists()
    inspect("missing.json", valid=False)
    assert inspect(sample).count("Unlinked") == 3
    example_links = Path(sample).with_name("home-assistant-links.example.json")
    assert inspect(sample, example_links).count("Linked") == 3
    inspect(sample, "missing.json", valid=False)

    # Never inherit assignments from the read-only observer, even with two IDs.
    viewer = {"origin": "https://private-host", "subwoofers": ["switch.private_a", "switch.private_b"]}
    save(viewer)
    assert inspect().count("Unlinked") == 2
    # The explicit private file is the only source, even if the first file has links.
    assert inspect(example_links, local).count("Unlinked") == 2
    links = {"sub_b": {"entity_id": "switch.private_b"}, "lamp": {"entity_id": "switch.private_light"}}
    save({"switches": links})
    report = inspect()
    assert "Plug A   Unlinked" in report and "Plug B   Linked" in report
    assert "Unused assignments   1" in report
    assert "Reading lamp   Linked" in inspect(sample, local)
    save({"switches": links}, room)
    report = inspect()
    assert "Reading lamp   Linked" in report and "Subwoofer A   Unlinked" in report
    assert "Subwoofer B   Linked" in report and "Unused" not in report

    # An absent key is an unbound role. An explicit malformed link is an error.
    for value in (
        "switch.private_b",
        "light.private_a",
        "",
        "switch.",
        "switch.private/a",
        "switch.private_a?bad=1",
        "switch.private-A",
        None,
        1,
    ):
        save({"switches": {**links, "sub_a": {"entity_id": value}}})
        inspect(valid=False)
    for value in (None, "switch.private_a", {}, {"entity": "switch.private_a"}):
        save({"switches": {"sub_a": value}})
        inspect(valid=False)
    save({"switches": []})
    inspect(valid=False)
    local.write_text('{"home_assistant":{"switches":{"sub_a":{},"sub_a":{}}}}', encoding="utf8")
    inspect(valid=False)
