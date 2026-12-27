"""Render private trial results as an offline, read-only dial menu."""

import argparse
import json
import sqlite3
from pathlib import Path

from modules.closet_ir import ir_trial

from .ir_rows import field, item


def review(trial):
    cmd = trial["command"]
    origin = cmd.get("origin")
    info = [
        field("Target", trial["target"]),
        field("Remote mode", trial["mode"]),
        field("Local button", cmd["name"]),
    ]
    if origin:
        info += [
            field(label, origin[key])
            for key, label in (
                ("status", "Catalog warning"),
                ("button", "Catalog key"),
                ("profile", "Profile"),
            )
            if origin.get(key)
        ]
        info += [field("Same waveform", label) for label in origin.get("aliases", [])]
    if "sha256" in cmd:
        info += [
            item(f"{cmd['carrier_hz']} Hz", f"{cmd['timing_count']} timings"),
            item("Signal ID", cmd["sha256"][:16]),
            field("UTC", trial["updated_utc"]),
        ]
    else:
        info.append(item("Simulated button", "Example only"))

    state = trial["state"]
    status = {"prepared": "Ready for review", "attempted": "Needs observation"}.get(
        state, state.replace("-", " ").capitalize()
    )
    evidence = trial.get("observation") or "No result recorded"
    rows = [
        field(status, evidence),
        field("Expected effect", trial["expect"]),
        field("How to check", trial["check"]),
        item("Button details", cmd["name"], info),
    ]
    button = cmd["name"].split(".")[-1].replace("_", " ").capitalize()
    return item(f"{trial['id']}. {button}", f"{status} / {trial['target']}", rows)


def examples():
    """Use fictional buttons only. The public catalog never reads the journal."""
    samples = [
        ("info", "prepared", None, "Info banner opens"),
        ("menu", "worked", "Disc menu opened", "Disc menu opens"),
        ("back", "wrong-effect", "Setup menu opened", "Menu closes"),
        ("display", "no-response", "No visible change", "Info banner opens"),
    ]
    return item(
        "Trial examples",
        "Simulated observations",
        [
            review(
                {
                    "id": i,
                    "target": "Demo player",
                    "command": {"name": "demo." + key},
                    "mode": "Demo remote",
                    "expect": expect,
                    "check": "Watch the TV screen",
                    "state": state,
                    "observation": note,
                }
            )
            for i, (key, state, note, expect) in enumerate(samples, 1)
        ],
    )


def write_menu(journal, directory):
    output = directory / "trials.local.json"
    if output.resolve() == journal.resolve():
        raise ValueError("Use a separate folder for the preview")
    rows = [review(trial) for trial in ir_trial.history(journal)]
    if not rows:
        rows.append(item("No trials yet", "Prepare a test with ir_trial"))
    page = {"version": 1, "source": "IR trials", **item("IR trials", "Read only", rows)}
    directory.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(page, ensure_ascii=False) + "\n", encoding="utf-8")
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--journal", type=Path, default=ir_trial.DEFAULT_JOURNAL)
    parser.add_argument("--directory", type=Path, default=Path("build/ir"))
    args = parser.parse_args()
    try:
        print(write_menu(args.journal, args.directory))
    except (ValueError, OSError, sqlite3.Error) as error:
        raise SystemExit(str(error)) from None
