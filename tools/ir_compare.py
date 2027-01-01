"""Compare four learned presses with named catalog keys, including non-matches."""

import json

from modules.closet_ir import catalog_cli, ir_catalog, ir_match


def shape(frame):
    # This count assumes one leading pair and one final mark. It is not a decoder.
    return {
        "timing_count": len(frame),
        "first_mark_us": frame[0],
        "first_space_us": -frame[1] if len(frame) > 1 else None,
        "interior_pairs": (len(frame) - 3) // 2 if len(frame) >= 3 else None,
    }


def repeat_checks(parts, limit):
    """Describe everything an explicit gap removes from the two-key search."""
    first = parts[0]
    checks = []
    for other in parts[1:]:
        error = ir_match.difference(first, other) if len(first) == len(other) else None
        if error is None:
            status = "Different length"
        elif limit is None:
            status = "No tolerance"
        elif error > limit:
            status = "Different timings"
        else:
            status = "Within tolerance"
        checks.append({**shape(other), "max_error_us": error, "status": status})
    return checks


def comparison(profile, label, entries, frames):
    entry = entries.get(label)
    if entry is None:
        return {"button": label, "status": "Key missing"}
    if "error" in entry:
        return {"button": label, "status": "Unusable key", "reason": entry["error"]}
    reference = entry["signal"]["timings_us"]
    return {
        **ir_catalog.preview(profile, label, entry),
        **shape(reference),
        # Do not trim, pad, or score the shared prefix of a different-length frame.
        "length_delta": [len(f) - len(reference) for f in frames],
        "max_error_us": [
            ir_match.difference(f, reference) if len(f) == len(reference) else None for f in frames
        ],
    }


def compare(db, args):
    report, signals = ir_match.from_library(db, args)
    frames = []
    presses = {}
    for slot, signal in zip(("A1", "A2", "B1", "B2"), signals, strict=True):
        timings = signal["timings_us"]
        parts = ir_match.segments(timings, args.gap_us)
        frames.append(parts[0])
        button = report["buttons"][0 if slot.startswith("A") else 1]
        presses[slot] = {
            "assumed_carrier_hz": signal["carrier_hz"],
            "later_frames": repeat_checks(parts, button["tolerance_us"]),
            "first_frame": shape(parts[0]),
            "gaps_us": [-t for t in timings if args.gap_us and t <= -args.gap_us],
        }

    references = []
    for profile, left, right in args.reference:
        entries = db.entries(profile)
        references.append(
            {
                "profile": profile,
                "A": comparison(profile, left, entries, frames[:2]),
                "B": comparison(profile, right, entries, frames[2:]),
            }
        )
    return {"search": report, "presses": presses, "references": references}


def main(argv=None):
    parser = ir_match.parser()
    parser.description = __doc__
    parser.add_argument(
        "--reference",
        nargs=3,
        action="append",
        required=True,
        metavar=("PROFILE", "KEY_A", "KEY_B"),
        help="Exact profile and labels to inspect even if excluded from the search. May be repeated.",
    )
    args = parser.parse_args(argv)
    with catalog_cli.pinned(args.archive) as db:
        return compare(db, args)


if __name__ == "__main__":
    try:
        print(json.dumps(main(), indent=2))
    except (OSError, ValueError) as error:
        raise SystemExit(str(error)) from None
