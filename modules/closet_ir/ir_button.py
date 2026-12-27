"""Make one dial button or resolve a layout against the local catalog. No network or IR."""

import argparse
import json
from contextlib import ExitStack, contextmanager
from functools import cache
from pathlib import Path

from . import ir_library
from .waveform import checked_signal

REFERENCE = ("database", "revision", "profile", "button")
HOME_SLOTS = ("top", "right", "bottom", "left")  # Clockwise, like puck::irSlot.


@contextmanager
def layout_catalog(path):
    """Check the ZIP once per layout, and only if a button references it."""
    with ExitStack() as stack:

        @cache
        def get_catalog():
            from .catalog_cli import pinned

            return stack.enter_context(pinned(path))

        yield get_catalog


def resolve(source, get_catalog):
    """Return the exact frame and its preview. Never substitute an alias or a newer revision."""
    if not isinstance(source, dict):
        raise ValueError("Expected one IR source")
    if source.keys() == {"carrier_hz", "timings_us"}:
        signal = checked_signal(source)
        return signal, {
            "status": "Embedded frame",
            "carrier_hz": signal["carrier_hz"],
            "timing_count": len(signal["timings_us"]),
            "duration_us": sum(map(abs, signal["timings_us"])),
        }

    if source.keys() != set(REFERENCE) or source["database"] != "OpenInfrared":
        raise ValueError("Expected an OpenInfrared reference or an embedded frame")
    from .ir_catalog import preview

    db = get_catalog()
    if source["revision"] != db.revision:
        raise ValueError("Different OpenInfrared revision. Review the button before replacing it.")
    profile, key = source["profile"], source["button"]
    if not all(isinstance(part, str) and part.strip() for part in (profile, key)):
        raise ValueError("Expected a catalog profile and button")
    entries = db.entries(profile)
    if key not in entries:
        raise ValueError("Missing exact catalog button. Check spelling and case.")
    entry = entries[key]
    if "error" in entry:
        raise ValueError(entry["error"])
    return entry["signal"], {**source, **preview(profile, key, entry)}


def from_library(name, library, get_catalog):
    """Only hand-learned/custom entries carry their own waveform into a layout."""
    saved = ir_library.entry(name, library)
    signal = checked_signal(saved)
    if "origin" not in saved:
        return signal
    origin = saved["origin"]
    if not isinstance(origin, dict):
        raise ValueError("Invalid catalog origin")
    source = {k: origin.get(k) for k in REFERENCE}
    if resolve(source, get_catalog)[0] != signal:
        raise ValueError("Saved frame differs from its catalog key. Review the import.")
    return source


def read_layout(path):
    # Match the dial's JSON reader. Two definitions for a position or key
    # would otherwise silently select the last one.
    def unique(pairs):
        obj = dict(pairs)
        if len(obj) != len(pairs):
            raise ValueError("Duplicate JSON key in layout")
        return obj

    return json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=unique)


def check_label(label):
    if not isinstance(label, str) or not label.strip() or len(label.encode()) > 64 or not label.isprintable():
        raise ValueError("Use a short, printable button label")


def home_buttons(doc, get_catalog):
    """Resolve each IR action once for both the preview and the manual pack."""
    if not isinstance(doc, dict) or not isinstance(doc.get("pages", {}), dict):
        raise ValueError("Expected a layout document")
    home = doc.get("pages", {}).get("home", {})
    if not isinstance(home, dict):
        raise ValueError("Expected an object at pages.home")
    for slot, action in home.items():
        if isinstance(action, str):
            continue
        if slot not in HOME_SLOTS or not isinstance(action, dict):
            raise ValueError(f"Invalid IR button at pages.home.{slot}")
        # The wheel parser validates equipment actions. Never skip a mixed IR object.
        if "ir" not in action and "device" in action and "action" in action:
            continue
        if action.keys() != {"ir", "label"}:
            raise ValueError(f"Invalid IR button at pages.home.{slot}")
        try:
            check_label(action["label"])
            signal, preview = resolve(action["ir"], get_catalog)
        except ValueError as error:
            raise ValueError(f"pages.home.{slot}: {error}") from error
        yield slot, action, signal, preview


def inspect_home(doc, get_catalog):
    return {slot: preview for slot, _, _, preview in home_buttons(doc, get_catalog)}


def main(argv=None):
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("--archive", type=Path)
    commands = cli.add_subparsers(dest="command", required=True)
    saved = commands.add_parser("saved", help="Print a button from commands.local.json")
    saved.add_argument("name")
    saved.add_argument("label")
    saved.add_argument("--library", type=Path, default=ir_library.DEFAULT_PATH)
    direct = commands.add_parser("catalog", help="Print a button for an exact OpenInfrared key")
    direct.add_argument("profile")
    direct.add_argument("button")
    direct.add_argument("label")
    check = commands.add_parser("check", help="Resolve Home IR buttons without printing timings")
    check.add_argument("config", type=Path)
    args = cli.parse_args(argv)
    with layout_catalog(args.archive) as get_catalog:
        if args.command == "check":
            return inspect_home(read_layout(args.config), get_catalog)
        check_label(args.label)
        if args.command == "saved":
            source = from_library(args.name, args.library, get_catalog)
        else:
            source = {
                "database": "OpenInfrared",
                "revision": get_catalog().revision,
                "profile": args.profile,
                "button": args.button,
            }
            resolve(source, get_catalog)
        return {"label": args.label, "ir": source}


if __name__ == "__main__":
    try:
        print(json.dumps(main(), indent=2))
    except (OSError, ValueError) as error:
        raise SystemExit(str(error)) from None
