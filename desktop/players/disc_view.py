"""Show one Panasonic Blu-ray player's playback on the Windows dial. Read only."""

import sys
from dataclasses import asdict
from itertools import cycle
from time import monotonic

from player_pipe import ROOT, display, options


def demo_samples():
    for state, position, duration in [
        ("PLAYING", 2640, 6600),
        ("PAUSED", 2644, 6600),
        ("PLAYING", 2750, None),
        ("STOPPED", None, None),
        ("STANDBY", None, None),
    ]:
        yield {
            "demo": True,
            "playback": {
                "state": state,
                "position_ms": position * 1000 if position is not None else None,
                "duration_ms": duration * 1000 if duration else None,
            },
        }
    yield {"demo": True, "unavailable": True}


def samples(reports):
    while True:
        started = monotonic()
        report = next(reports, None)
        if report is None:
            return
        sample = {"read_ms": round((monotonic() - started) * 1000)}
        if report.state == "UNAVAILABLE":
            sample["unavailable"] = True
        else:
            sample["playback"] = asdict(report)
        yield sample


def main():
    args = options(__doc__)
    if args.demo:
        display(["--disc-feed"], cycle(demo_samples()), 4, settings=args.display)
        return

    sys.path.insert(0, str(ROOT / "modules" / "panasonic_bluray"))
    try:
        import disc_status
    except ModuleNotFoundError:
        sys.exit("Use the Python environment from modules/panasonic_bluray/README.md for --host.")
    flags = ["--disc-feed"]
    if args.denon_input:
        flags.append(args.denon_input)
    display(flags, samples(disc_status.readings(args.host)), settings=args.display)


if __name__ == "__main__":
    main()
