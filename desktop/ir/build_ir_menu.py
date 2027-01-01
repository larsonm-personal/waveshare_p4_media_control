"""Build an offline, label-only room menu from the pinned external IR archive."""

import argparse
import json
from collections import defaultdict
from pathlib import Path

from modules.closet_ir import catalog_cli, ir_library
from third_party.python import openinfrared

from . import ir_match_menu, ir_review_menu, ir_trial_menu
from .ir_functions import by_function, words
from .ir_rows import check_destination, check_notice, item, key_item, profile_menu, write_menu

# Catalog paths identify code families, not the equipment installed in the room.
ROOM = [
    ("Denon AVR", "AV Receiver/Denon", "DNK-04-01"),
    ("Panasonic disc", "DVD/Panasonic", "PAN-B0-00"),
    ("LG TV", "TV/LG", "NEC-04"),
    ("Roku box", "Cable Box/Roku", "Roku_4k"),
]
# A few remotes with relevant button labels live outside the device folders.
EXTRA = {
    "Denon AVR": ["Other/denon/DENON_RC1120_2", "Other/denon/RC-896", "Other/denon/Denon_RC-1075"],
    "Panasonic disc": ["Other/panasonic/Panasonic_EUR7617010", "Other/panasonic/Panasonic_N2QAYB000010"],
}


def commonprefix(labels):
    """Shared text up to the first differing character in the two extreme labels."""
    first, last = min(labels), max(labels)
    for i, (a, b) in enumerate(zip(first, last, strict=False)):
        if a != b:
            return first[:i]
    return first


def prefixes(rows):
    """Break up long lists at the first differing letter, e.g. INPUT A..., INPUT B..."""
    if len(rows) <= 12:
        return rows
    labels = [words(row["title"]) for row in rows]
    width = len(commonprefix(labels)) + 1
    buckets = defaultdict(list)
    for label, row in zip(labels, rows, strict=True):
        buckets[label[:width]].append(row)
    if len(buckets) == 1:
        return rows  # Same name, different families.
    grouped = []
    for keys in buckets.values():
        if len(keys) == 1:
            grouped.append(keys[0])
            continue
        prefix = commonprefix([words(k["title"]) for k in keys]).strip()
        grouped.append(item(prefix + "...", f"{len(keys)} results", prefixes(keys)))
    return grouped


def function_menu(profiles):
    groups = []
    for section, results in by_function(profiles):
        keys = [key_item(profile, key, profiles[profile][key], matches) for key, profile, matches in results]
        groups.append(item(section, f"{len(keys)} results", prefixes(keys)))
    return item("Find by function", "Across remote families", groups)


def room_profiles(profiles, role, folder, first):
    matches = [p for p in profiles if p.casefold().startswith(folder.casefold() + "/")]
    matches.sort(key=lambda p: p.split("/")[-1] != first)
    matches[1:1] = EXTRA.get(role, [])
    return matches


def room_menu(db):
    profiles = db.profiles()
    devices = []
    for role, folder, first in ROOM:
        matches = room_profiles(profiles, role, folder, first)
        sources = {p: db.entries(p) for p in matches}
        candidates = [menu for p, entries in sources.items() if (menu := profile_menu(p, entries))]
        total = sum(map(len, sources.values()))
        usable = sum("signal" in e for entries in sources.values() for e in entries.values())
        print(f"{role}: {len(candidates)}/{len(matches)} profiles, {usable}/{total} labels passed conversion")
        if candidates:
            devices.append(
                item(role, f"{len(candidates)} families / find a key", [function_menu(sources), *candidates])
            )
    return {"title": "IR remotes", "items": devices}


def directory(db, stream):
    """One JSON line per brand. Only the type, letter and brand index loads at startup."""
    types = defaultdict(lambda: defaultdict(lambda: defaultdict(list)))
    profiles = db.profiles()
    for path in profiles:
        # The archive uses a slash in "iPod / MP3" and one nested model path.
        kind, brand, _ = path.replace(" / ", " + ").split("/", 2)
        initial = brand[0].upper() if brand[0].isalpha() else "#"
        types[kind][initial][brand].append(path)
    categories = []
    missing = item(
        "Brand missing?",
        "Other or a learned key",
        [
            item("Check Other", "Some handsets are listed there"),
            item("Check the remote ID", "It may differ from the device"),
            item("Learn a key", "Use the closet IR client"),
        ],
    )
    for kind, initials in types.items():
        letters = []
        for initial, brands in sorted(initials.items()):
            rows = []
            for brand, paths in brands.items():
                families = []
                for path in paths:
                    entries = db.entries(path)
                    remote = profile_menu(path, entries)
                    families.append(remote or item(path.split("/")[-1], "No usable keys"))
                row = item(brand, f"{kind} / {len(paths)} profiles")
                row["offset"] = stream.tell()
                page = item(brand, row["note"], families)
                stream.write((json.dumps(page, ensure_ascii=False, separators=(",", ":")) + "\n").encode())
                rows.append(row)
            letters.append(item(initial, f"{len(rows)} brands", [*rows, missing]))
        count = sum(len(brands) for brands in initials.values())
        categories.append(item(kind, f"{count} brands", [*letters, missing]))
    return item("Browse by brand", f"All {len(profiles):,} profiles", categories)


def build(db, output):
    """Check all destinations before streaming the large brand directory."""
    brands = output.with_name("brands.jsonl")
    check_destination(output, "OpenInfrared", "IR remotes")
    check_notice(output, db.license_bytes())
    if output.resolve() == brands.resolve() or brands.is_symlink():
        raise ValueError("Choose separate files for the menu and the brand directory")
    if brands.exists():
        error = "Choose a separate folder for the brand directory"
        try:
            with brands.open("rb") as stream:
                first = json.loads(stream.readline())
        except ValueError as exc:
            raise ValueError(error) from exc
        if (
            not isinstance(first, dict)
            or set(first) != {"title", "note", "items"}
            or not isinstance(first["note"], str)
            or not first["note"].endswith(" profiles")
            or not isinstance(first["items"], list)
        ):
            raise ValueError(error)

    menu = room_menu(db)
    output.parent.mkdir(parents=True, exist_ok=True)
    with ir_library.replacing(brands) as stream:
        menu["items"].append(directory(db, stream))
        menu["items"].append(ir_match_menu.examples(db))
        menu["items"].append(ir_trial_menu.examples())
        menu["items"].append(ir_review_menu.examples())
    write_menu(db, menu, output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, help="Use this verified local ZIP, without downloading")
    parser.add_argument("--output", type=Path, default=Path("build/ir/menu.json"))
    args = parser.parse_args()
    if not args.archive:
        openinfrared.fetch()
    with catalog_cli.pinned(args.archive) as db:
        build(db, args.output)
    print(f"Offline menu: {args.output}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as error:
        raise SystemExit(str(error)) from None
