"""Compare saved OpenInfrared buttons with the pinned local archive. Read only."""

import argparse
import json
from pathlib import Path

from . import ir_catalog as catalog
from . import ir_library
from .waveform import checked_signal


def compare(name, saved, entries):
    """Compare one imported signal against the exact profile and case-sensitive key."""
    origin = saved["origin"]
    profile, key = origin["profile"], origin["button"]
    result = {
        "name": name,
        "profile": profile,
        "button": key,
        "saved_revision": origin["revision"],
        "saved_status": origin.get("status"),
        "saved_aliases": origin.get("aliases", []),
    }
    try:
        before = checked_signal(saved)
    except ValueError as error:
        return dict(result, state="Invalid saved signal", reason=str(error))
    result.update(saved_hz=before["carrier_hz"], saved_count=len(before["timings_us"]))
    if entries is None:
        return dict(result, state="Profile missing")

    entry = entries.get(key)
    if entry is None or "error" in entry or entry["signal"] != before:
        # A surviving frame under another label is a clue, never a replacement.
        result["old_signal_labels"] = sorted(
            label for label, other in entries.items() if other.get("signal") == before
        )
    if entry is None:
        return dict(result, state="Key missing")
    if "error" in entry:
        return dict(result, state="Unusable key", reason=entry["error"])

    summary = catalog.preview(profile, key, entry)
    old = set(result["saved_aliases"])
    new = set(summary["aliases"])
    frame = entry["signal"]
    changes = []
    if before["carrier_hz"] != frame["carrier_hz"]:
        changes.append("Carrier")
    if before["timings_us"] != frame["timings_us"]:
        changes.append("Timings")
    if changes:
        state = "Signal changed"
    elif new - old:
        state = "New alias"
    elif old - new:
        state = "Alias removed"
    elif result["saved_status"] != summary["status"]:
        state = "Warning changed"
    else:
        state = "Unchanged"
    return dict(
        result,
        state=state,
        changes=changes,
        current_status=summary["status"],
        current_hz=summary["carrier_hz"],
        current_count=summary["timing_count"],
        added_aliases=sorted(new - old),
        removed_aliases=sorted(old - new),
    )


def review(db, library):
    """Decode only referenced families, once each. Leave hand-learned buttons alone."""
    if not library.is_file():
        raise ValueError("Missing IR library. Specify --library or save a candidate first.")
    profiles = set(db.profiles())
    decoded = {}
    rows = []
    commands = ir_library.load(library)
    for name, saved in commands.items():
        if not isinstance(saved, dict):
            raise ValueError(f"Invalid IR entry for {name}")
        origin = saved.get("origin")
        if not isinstance(origin, dict) or origin.get("database") != "OpenInfrared":
            continue
        aliases = origin.get("aliases", [])
        if (
            not all(isinstance(origin.get(k), str) for k in ("profile", "button", "revision"))
            or not isinstance(origin.get("status", ""), str)
            or not isinstance(aliases, list)
            or not all(isinstance(a, str) for a in aliases)
        ):
            raise ValueError(f"Invalid OpenInfrared origin for {name}")
        profile = origin["profile"]
        if profile in profiles and profile not in decoded:
            decoded[profile] = db.entries(profile)
        rows.append(compare(name, saved, decoded.get(profile)))
    rows.sort(key=lambda row: (row["state"] == "Unchanged", row["name"]))
    return {
        "database": "OpenInfrared",
        "revision": db.revision,
        "buttons": rows,
        "skipped": len(commands) - len(rows),
    }


def parser(*, archive=None):
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("--library", type=Path, default=ir_library.DEFAULT_PATH)
    cli.add_argument("--archive", type=Path, default=archive, help="Pinned local OpenInfrared ZIP")
    return cli


if __name__ == "__main__":
    from .catalog_cli import pinned

    args = parser().parse_args()
    try:
        with pinned(args.archive) as db:
            print(json.dumps(review(db, args.library), indent=2))
    except (ValueError, OSError) as error:
        raise SystemExit(str(error)) from None
