"""Check a private manual IR export against selected trials without sending or rewriting it."""

import argparse
import json
import sqlite3
import sys
from pathlib import Path

from desktop.remotes import catalog, pack
from modules.closet_ir import ir_button, ir_library, ir_pack, ir_trial, waveform

CHECKER = (
    catalog.ROOT
    / "build"
    / ("Release/puck_remote_check.exe" if sys.platform == "win32" else "puck_remote_check")
)


def check_emitter(path, selected):
    if len({trial["node"] for trial, _ in selected.values()}) != 1:
        raise ValueError("Choose trials from one IR transmitter per emitter file")
    # The emitter file has no trial IDs. Require the complete device/key inventory,
    # including spelling and case, and reject duplicate keys before comparing frames.
    groups = ir_button.read_layout(path)
    expected = {}
    for name, (_, signal) in selected.items():
        device, command = name.split(".", 1)
        expected.setdefault(device, {})[command] = signal
    if not isinstance(groups, dict) or groups.keys() != expected.keys():
        raise ValueError("The emitter device names differ from the trial selection")
    for device, keys in expected.items():
        actual = groups[device]
        if not isinstance(actual, dict) or actual.keys() != keys.keys():
            raise ValueError(f"Command names differ for {device}")
        for command, signal in keys.items():
            frame = actual[command]
            if waveform.checked_signal(frame) != signal or frame != signal:
                raise ValueError(f"Different exported signal for {device}.{command}")
    return groups


def check_names(groups, room, emitter, checker, profiles):
    if not emitter.startswith("infrared."):
        raise ValueError("Choose the infrared.* entity assigned to this file")
    bindings = catalog.validate(checker, room.read_bytes(), "--ir")
    assignments = {}
    for role, choice in bindings["remotes"].items():
        ir = choice.get("ir")
        if choice.get("mode", "ip_only") == "ip_only" or not ir or ir["destination"] != emitter:
            continue
        # Reuse the packer's checks for matching artwork, revisions, and button IDs.
        pack.selected(checker, profiles, role, choice)
        assignments[role] = ir
    roku = bindings.get("roku_ir")
    if roku and roku["destination"] == emitter:
        assignments["roku"] = roku

    checked = {}
    missing = []
    for role, ir in assignments.items():
        for button, command in ir["commands"].items():
            device = ir["device"]
            if command not in groups.get(device, {}):
                missing.append(f"{role}.{button}")
            else:
                checked[f"{role}.{button}"] = f"{device}.{command}"
    if missing:
        raise ValueError("No matching emitter command for " + ", ".join(missing))
    if not checked:
        raise ValueError("No IR assignments for that emitter in an IR-enabled mode")
    return checked


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("trials", type=int, nargs="+", help="Worked trial IDs used for the export")
    parser.add_argument("--library", type=Path, default=ir_library.DEFAULT_PATH)
    parser.add_argument("--journal", type=Path, default=ir_trial.DEFAULT_JOURNAL)
    files = parser.add_mutually_exclusive_group(required=True)
    files.add_argument("--module", type=Path, help="Existing private Rust module")
    files.add_argument("--home-assistant", type=Path, help="Existing emitter JSON file")
    parser.add_argument("--layout", type=Path, help="Home layout used with --module")
    parser.add_argument("--archive", type=Path, help="Pinned local catalog for --layout")
    parser.add_argument("--room", type=Path, help="Also check IR command names in this room.jsonc")
    parser.add_argument("--emitter", help="One infrared.* destination in --room")
    parser.add_argument(
        "--profiles", type=Path, help="Handset folder for --room (defaults to shipped profiles)"
    )
    parser.add_argument("--checker", type=Path, help="Path to puck_remote_check")
    args = parser.parse_args(argv)
    if (args.archive and not args.layout) or (args.layout and not args.module):
        parser.error("Use --archive with --layout and --layout with --module")
    check_room = args.room or args.emitter is not None or args.profiles or args.checker
    if check_room and not (args.home_assistant and args.room and args.emitter):
        parser.error("Checking IR assignments needs --home-assistant, --room and --emitter")

    selected = ir_pack.select(args.trials, args.library, args.journal)
    bindings = {}
    if args.module:
        if args.layout:
            with ir_button.layout_catalog(args.archive) as get_catalog:
                bindings = ir_pack.bind_home(ir_button.read_layout(args.layout), selected, get_catalog)
        if args.module.read_bytes() != ir_pack.render(selected, bindings).encode("utf-8"):
            raise ValueError("Module differs. Check the trial order, Home layout and generator version.")
    else:
        groups = check_emitter(args.home_assistant, selected)
        if args.room:
            bindings = check_names(
                groups, args.room, args.emitter, args.checker or CHECKER, args.profiles or catalog.PROFILES
            )
    return {
        "status": "Export matches selected manual trials",
        "bindings": bindings,
        "buttons": [
            {"trial": row["id"], "name": name, "source": row["command"].get("origin", "learned")}
            for name, (row, _) in selected.items()
        ],
    }


if __name__ == "__main__":
    try:
        print(json.dumps(main(), indent=2))
    except (OSError, ValueError, sqlite3.Error) as error:
        raise SystemExit(str(error)) from None
