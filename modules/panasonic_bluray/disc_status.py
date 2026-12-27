"""Read playback from one Panasonic Blu-ray player without sending any keys."""

import argparse
import json
import sys
from dataclasses import asdict, dataclass
from http.client import HTTPException
from time import sleep

from panacotta import PanasonicBD


@dataclass(frozen=True)
class Reading:
    state: str
    position_ms: int | None = None
    duration_ms: int | None = None


def snapshot(player: PanasonicBD) -> Reading:
    """Keep only the current title's measured times, when available."""
    try:
        state, position, duration = player.get_play_status()
    except (OSError, HTTPException, ValueError, IndexError):
        return Reading("UNAVAILABLE")

    # panacotta also calls a failed network request "off". Only an actual
    # standby reply gives us information about power.
    if state in ("off", "error"):
        return Reading("UNAVAILABLE")
    if state in ("standby", "stopped"):
        return Reading(state.upper())
    if state not in ("playing", "paused"):
        return Reading("UNKNOWN")

    # Some players can report elapsed time but no title length.
    elapsed = position * 1000 if position >= 0 else None
    length = duration * 1000 if duration > 0 and duration >= position else None
    return Reading(state.upper(), elapsed, length)


def readings(host: str):
    """The caller sets the pace. Stop after three consecutive failed reads."""
    player = PanasonicBD(host)
    failures = 0
    while failures < 3:
        report = snapshot(player)
        failures = failures + 1 if report.state == "UNAVAILABLE" else 0
        yield report


def main() -> int:
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("host", help="Address of one player on the local subnet")
    cli.add_argument("--watch", action="store_true", help="Read again after two seconds")
    args = cli.parse_args()
    try:
        for report in readings(args.host):
            print(json.dumps(asdict(report)), flush=True)
            if not args.watch:
                return int(report.state == "UNAVAILABLE")
            sleep(2)
    except KeyboardInterrupt:
        return 130
    print("Three failed reads. Check the player and its network connection.", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
