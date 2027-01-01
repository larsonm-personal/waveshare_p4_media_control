"""Shortlist remote families from two presses each of two different buttons, offline."""

import argparse
import json
from pathlib import Path

from .waveform import checked_signal


def segments(timings, gap_us):
    """Keep the whole recording unless the caller identified a repeat gap."""
    if gap_us is None:
        return [timings]
    frames = [[]]
    for t in timings:
        if t <= -gap_us:
            frames.append([])
        else:
            frames[-1].append(t)
    if len(frames[0]) < 3:
        raise ValueError("Gap splits the first mark/space pair. Check --gap-us.")
    return frames


def difference(a, b):
    """Largest error of any mark or space. One changed bit must not average away."""
    return max(abs(x - y) for x, y in zip(a, b, strict=True))


class Button:
    def __init__(self, first, second, gap_us, tolerance_us):
        raw = [checked_signal(s)["timings_us"] for s in (first, second)]
        trials = [segments(s, gap_us) for s in raw]
        self.frames = [trial[0] for trial in trials]
        a, b = self.frames
        spread = difference(a, b) if len(a) == len(b) else None
        self.limit = spread if tolerance_us is None else tolerance_us
        self.report = {
            "frame_lengths": [[len(frame) for frame in trial] for trial in trials],
            "longest_space_us": [-min(s[1::2]) for s in raw],
            "spread_us": spread,
            "tolerance_us": self.limit,
            "profiles": 0,
        }

    def closest(self, entries):
        """Retain equal best frames, with all names for each exact catalog alias."""
        best = self.limit
        matches = []
        for name, entry in entries.items():
            if "error" in entry or name != entry["labels"][0]:
                continue
            timings = entry["signal"]["timings_us"]
            if len(timings) != len(self.frames[0]):
                continue
            error = max(difference(timings, frame) for frame in self.frames)
            if error < best:
                best = error
                matches.clear()
            if error == best:
                matches.append(entry["labels"])
        if matches:
            self.report["profiles"] += 1
            return {"error_us": best, "labels": matches}
        return None


def search(db, signals, *, contains="", gap_us=None, tolerance_us=None):
    """Use signed timing data only. A receiver capture cannot tell us the carrier."""
    if (gap_us is not None and gap_us <= 0) or (tolerance_us is not None and tolerance_us < 0):
        raise ValueError("Expected a positive repeat gap and a nonnegative timing tolerance")
    first, second, third, fourth = signals
    a = Button(first, second, gap_us, tolerance_us)
    b = Button(third, fourth, gap_us, tolerance_us)
    report = {
        "revision": db.revision,
        "gap_us": gap_us,
        "buttons": [a.report, b.report],
        "searched": 0,
        "matches": [],
    }
    for button in (a, b):
        spread = button.report["spread_us"]
        if spread is None:
            return dict(report, status="Repeat lengths differ")
        if spread > button.limit:
            return dict(report, status="Repeats disagree")
    if len(a.frames[0]) == len(b.frames[0]):
        # With overlapping tolerances a single shared key could satisfy both tests.
        separation = min(difference(x, y) for x in a.frames for y in b.frames)
        if separation <= a.limit + b.limit:
            return dict(report, status="Keys too similar")

    matches = report["matches"]
    for profile in db.profiles():
        if contains.casefold() not in profile.casefold():
            continue
        report["searched"] += 1
        entries = db.entries(profile)
        left, right = a.closest(entries), b.closest(entries)
        if left and right:
            matches.append(
                {
                    "profile": profile,
                    "buttons": [left, right],
                    "worst_us": max(left["error_us"], right["error_us"]),
                }
            )
    if not matches:
        return dict(report, status="No match" if report["searched"] else "No profiles")
    matches.sort(key=lambda m: m["worst_us"])
    tied = sum(m["worst_us"] == matches[0]["worst_us"] for m in matches)
    return dict(report, status="Tied families" if tied > 1 else "Candidate only", best_count=tied)


def parser(*, archive=None):
    from .ir_library import DEFAULT_PATH

    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("captures", nargs=4, metavar="NAME", help="Saved presses in order A1 A2 B1 B2")
    cli.add_argument("--library", type=Path, default=DEFAULT_PATH)
    cli.add_argument("--archive", type=Path, default=archive)
    cli.add_argument("--contains", default="", help="Limit search to profile paths containing this text")
    cli.add_argument("--gap-us", type=int, help="Split at spaces at least this long and compare first frames")
    cli.add_argument(
        "--tolerance-us", type=int, help="Maximum per-timing error (default: each key's own spread)"
    )
    return cli


def from_library(db, args):
    """Keep all four identity checks and the comparison on the same snapshot."""
    from .ir_library import capture_record, load

    commands = load(args.library)
    if len(set(args.captures)) != 4:
        raise ValueError("Use four distinct, separately saved presses in order A1 A2 B1 B2")
    seen = set()
    signals = []
    for name in args.captures:
        if name not in commands:
            raise ValueError(f"Unknown IR command {name}")
        entry = commands[name]
        if not isinstance(entry, dict) or "origin" in entry:
            raise ValueError("Use locally learned buttons instead of a catalog import.")
        if "capture" in entry:
            record = capture_record(entry["capture"])
            identity = record["boot"], record["id"]
            if identity in seen:
                raise ValueError("Two buttons use the same capture. Learn four separate presses.")
            if record.get("similar"):
                raise ValueError("Possible repeat. Pause and learn another short press.")
            seen.add(identity)
        signals.append(checked_signal(entry))
    report = search(db, signals, contains=args.contains, gap_us=args.gap_us, tolerance_us=args.tolerance_us)
    report["capture_ids_checked"] = len(seen)
    return report, signals


def run(db, args):
    report, _ = from_library(db, args)
    return report


if __name__ == "__main__":
    from .catalog_cli import pinned

    args = parser().parse_args()
    try:
        with pinned(args.archive) as db:
            print(json.dumps(run(db, args), indent=2))
    except (OSError, ValueError) as error:
        raise SystemExit(str(error)) from None
