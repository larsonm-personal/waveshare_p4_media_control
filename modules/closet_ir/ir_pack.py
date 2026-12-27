"""Preview selected observed IR buttons or write a private C++17 header. Offline only."""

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
    # Preserve UTF-8 even with compilers using a different source code page.
    if not isinstance(text, str) or "\0" in text:
        raise ValueError("Invalid text in button metadata")
    return (
        '"'
        + "".join(
            chr(c) if 32 <= c <= 126 and c not in (34, 92) else f"\\{c:03o}" for c in text.encode("utf-8")
        )
        + '"'
    )


def render(selected, home=None):
    frames, rows = [], []
    index_for = {}
    for index, (name, (trial, signal)) in enumerate(selected.items()):
        index_for[name] = index
        cmd = trial["command"]
        origin = cmd.get("origin", {})
        labels = [
            name,
            origin.get("database", "local"),
            origin.get("revision", cmd["sha256"]),
            origin.get("profile", ""),
            origin.get("button", ""),
            origin.get("license", ""),
            origin.get("status", ""),
            " / ".join(origin.get("aliases", [])),
        ]
        timings = signal["timings_us"]
        frames.append(f"inline constexpr std::int32_t frame{index}[] = {{")
        frames.extend(
            "    " + ", ".join(map(str, timings[offset : offset + 12])) + ","
            for offset in range(0, len(timings), 12)
        )
        frames.append("};")
        texts = ", ".join(map(literal, labels))
        rows.append(f"    {{{texts}, {trial['id']}, {signal['carrier_hz']}, {len(timings)}, frame{index}}},")
    positions = []
    for slot in ir_button.HOME_SLOTS:
        binding = (home or {}).get(slot)
        if binding:
            index = index_for[binding["name"]]
            positions.append(f"    {{{literal(binding['label'])}, &buttons[{index}]}},")
        else:
            positions.append("    {},")
    tables = "\n".join(
        [
            *frames,
            "",
            "inline constexpr ManualButton buttons[] = {",
            *rows,
            "};",
            "",
            "inline constexpr HomeBinding home[] = {",
            *positions,
            "};",
        ]
    )
    template = Path(__file__).with_suffix(".h.in").read_text(encoding="utf-8")
    return template.replace("@TABLES@", tables)


def write_pack(path, selected, home=None):
    if not path.name.endswith(".local.h"):
        raise ValueError("Use a private output name such as buttons.local.h")
    data = render(selected, home).encode("utf-8")
    temporary = None
    try:
        with NamedTemporaryFile(dir=path.parent, suffix=".local.h.tmp", delete=False) as temp:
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
    outputs.add_argument("--write", type=Path, metavar="FILE.local.h", help="Replace one private header")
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
