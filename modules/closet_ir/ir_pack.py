"""Preview selected observed IR buttons or write a private Rust module. Offline only."""

import argparse
import json
import sqlite3
from pathlib import Path
from tempfile import NamedTemporaryFile

from . import ir_button, ir_library, ir_trial


def earlier_attempt(other, trial):
    # Old journals have only second-resolution timestamps. An unresolved
    # tie cannot tell us that the successful attempt superseded the failure.
    if other.get("attempt_order") and trial.get("attempt_order"):
        return other["attempt_order"] < trial["attempt_order"]
    return other["attempted_utc"] < trial["attempted_utc"]


def select(numbers, library, journal):
    """Keep the current, independently observed frame for each requested button."""
    history = ir_trial.history(journal)
    trials = {row["id"]: row for row in history}
    selected = {}
    for number in numbers:
        trial = trials.get(number)
        if not trial or trial["state"] != "worked" or not (trial["observation"] or "").strip():
            raise ValueError(f"Trial {number} needs a recorded 'worked' observation")
        command = trial["command"]
        name = command["name"]
        if name in selected:
            raise ValueError(f"Choose just one trial for {name}")
        current, signal = ir_trial.candidate(name, library)
        if current != command:
            raise ValueError(f"{name} or its source changed since trial {number}. Test it again.")

        # A new plan or cancellation alone says nothing about the appliance.
        for other in history:
            if not other["attempted_utc"] or other["state"] == "worked":
                continue
            if earlier_attempt(other, trial):
                continue
            if other["command"]["name"] == name and all(
                other[field] == trial[field] for field in ("target", "mode", "node")
            ):
                raise ValueError(f"{name}: trial {other['id']} is later or tied and has no confirmed success")
        selected[name] = (trial, signal)
    if not selected:
        raise ValueError("Select at least one trial")
    return selected


def same_source(source, command):
    # A learned button has no catalog identity. Even an identical catalog
    # waveform cannot supply its trial, or vice versa.
    if "database" not in source:
        return "origin" not in command
    origin = command.get("origin", {})
    return all(origin.get(key) == source[key] for key in ir_button.REFERENCE)


def bind_home(doc, selected, get_catalog):
    """Resolve against the explicitly chosen trials, never by display label or alias."""
    home = {}
    for slot, action, signal, _ in ir_button.home_buttons(doc, get_catalog):
        matches = [
            trial
            for trial, frame in selected.values()
            if frame == signal and same_source(action["ir"], trial["command"])
        ]
        if not matches:
            raise ValueError(f"pages.home.{slot}: no selected trial matches this source and frame")
        if len(matches) > 1:
            ids = ", ".join(str(t["id"]) for t in matches)
            raise ValueError(f"pages.home.{slot}: choose just one matching trial from {ids}")
        trial = matches[0]
        home[slot] = {"label": action["label"], "name": trial["command"]["name"], "trial": trial["id"]}
    if not home:
        raise ValueError("The layout contains no Home IR buttons. Omit --layout for a named pack.")
    return home


def literal(text):
    """Quote Unicode scalars for Rust without depending on the source encoding."""
    if not isinstance(text, str) or "\0" in text:
        raise ValueError("Invalid text in button metadata")
    pieces = []
    for char in text:
        code = ord(char)
        if 0xD800 <= code <= 0xDFFF:
            raise ValueError("Invalid text in button metadata")
        if char in ('"', "\\"):
            pieces.append("\\" + char)
        elif 32 <= code <= 126:
            pieces.append(char)
        else:
            pieces.append(f"\\u{{{code:x}}}")
    return '"' + "".join(pieces) + '"'


def render(selected, home=None):
    frames, rows = [], []
    index_for = {}
    for index, (name, (trial, signal)) in enumerate(selected.items()):
        index_for[name] = index
        cmd = trial["command"]
        origin = cmd.get("origin", {})
        labels = {
            "name": name,
            "source": origin.get("database", "local"),
            "revision": origin.get("revision", cmd["sha256"]),
            "profile": origin.get("profile", ""),
            "key": origin.get("button", ""),
            "license": origin.get("license", ""),
            "warning": origin.get("status", ""),
            "aliases": " / ".join(origin.get("aliases", [])),
        }
        timings = signal["timings_us"]
        frames.append(f"static FRAME_{index}: [i32; {len(timings)}] = [")
        frames.extend(
            "    " + ", ".join(map(str, timings[offset : offset + 12])) + ","
            for offset in range(0, len(timings), 12)
        )
        frames.append("];")
        rows.append("    ManualButton {")
        rows.extend(f"        {key}: {literal(value)}," for key, value in labels.items())
        rows.append(f"        trial: {trial['id']},")
        rows.append(f"        carrier_hz: {signal['carrier_hz']},")
        rows.append(f"        timings_us: &FRAME_{index},")
        rows.append("    },")
    positions = []
    for slot in ir_button.HOME_SLOTS:
        binding = (home or {}).get(slot)
        if binding:
            index = index_for[binding["name"]]
            label = literal(binding["label"])
            positions.append(f"    Some(HomeBinding {{ label: {label}, button: &BUTTONS[{index}] }}),")
        else:
            positions.append("    None,")
    tables = "\n".join(
        [
            *frames,
            "",
            f"pub static BUTTONS: [ManualButton; {len(selected)}] = [",
            *rows,
            "];",
            "",
            "pub static HOME: [Option<HomeBinding>; 4] = [",
            *positions,
            "];",
        ]
    )
    template = Path(__file__).with_suffix(".rs.in").read_text(encoding="ascii")
    return template.replace("@TABLES@", tables)


def write_pack(path, selected, home=None):
    if not path.name.endswith(".local.rs"):
        raise ValueError("Use a private output name such as buttons.local.rs")
    data = render(selected, home).encode("utf-8")
    temporary = None
    try:
        with NamedTemporaryFile(dir=path.parent, suffix=".local.rs.tmp", delete=False) as temp:
            temporary = Path(temp.name)
            temp.write(data)
        temporary.replace(path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def write_ha(path, selected):
    """Export only the named, observed frames for one Home Assistant emitter."""
    if not path.name.endswith(".local.json"):
        raise ValueError("Use a private output name such as closet.local.json")
    if len({trial["node"] for trial, _ in selected.values()}) != 1:
        raise ValueError("Choose trials from one IR transmitter per file")
    groups = {}
    for name, (_, signal) in selected.items():
        device, command = name.split(".", 1)
        groups.setdefault(device, {})[command] = signal
    path.write_text(json.dumps(groups, indent=2) + "\n", encoding="utf-8")


def main(argv=None):
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("trials", type=int, nargs="+", help="Worked trial IDs, in display order")
    cli.add_argument("--library", type=Path, default=ir_library.DEFAULT_PATH)
    cli.add_argument("--journal", type=Path, default=ir_trial.DEFAULT_JOURNAL)
    cli.add_argument("--layout", type=Path, help="Bind Home IR positions from this saved layout")
    cli.add_argument("--archive", type=Path, help="Local pinned OpenInfrared ZIP")
    outputs = cli.add_mutually_exclusive_group()
    outputs.add_argument("--write", type=Path, metavar="FILE.local.rs", help="Replace one private module")
    outputs.add_argument(
        "--home-assistant", type=Path, metavar="FILE.local.json", help="Export named keys for one emitter"
    )
    args = cli.parse_args(argv)
    selected = select(args.trials, args.library, args.journal)
    home = {}
    if args.layout:
        with ir_button.layout_catalog(args.archive) as get_catalog:
            home = bind_home(ir_button.read_layout(args.layout), selected, get_catalog)
    if args.write:
        write_pack(args.write, selected, home)
    if args.home_assistant:
        write_ha(args.home_assistant, selected)
    return {
        "status": "written" if args.write or args.home_assistant else "preview only",
        "use": "manual only",
        "home": home,
        "timing_bytes": sum(4 * len(signal["timings_us"]) for _, signal in selected.values()),
        "buttons": [
            {"trial": trial["id"], "target": trial["target"], "mode": trial["mode"], **trial["command"]}
            for trial, _ in selected.values()
        ],
    }


if __name__ == "__main__":
    try:
        print(json.dumps(main(), indent=2))
    except (OSError, ValueError, sqlite3.Error) as error:
        raise SystemExit(str(error)) from None
