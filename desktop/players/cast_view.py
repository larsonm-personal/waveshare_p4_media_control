"""Display one Cast player's current status in the Windows puck. No commands."""

import sys
from dataclasses import asdict
from itertools import cycle
from time import monotonic

from player_pipe import ROOT, display, options


def demo_samples():
    receiver = {
        "demo": True,
        "cast_app_id": "Example",
        "hdmi_standby": False,
        "active_input": True,
        "volume_level": 0.4,
        "muted": False,
    }
    film = {
        "state": "PLAYING",
        "position_ms": 68000,
        "duration_ms": 160000,
        "rate": 1.0,
        "stream_type": "BUFFERED",
        "title": "Mountain crossing",
        "content_type": "video/mp4",
        "codecs": "avc1, mp4a",
    }
    yield dict(receiver, playback=film)
    yield dict(receiver, playback=dict(film, state="PAUSED", position_ms=72000))
    yield dict(receiver, playback=dict(film, position_ms=103000, rate=1.5))
    yield dict(
        receiver,
        playback={
            "state": "PLAYING",
            "stream_type": "LIVE",
            "title": "Harbor camera",
            "content_type": "video/webm",
        },
    )
    yield dict(receiver, cast_app_id=None, playback=None, active_input=False)
    yield {"demo": True, "unavailable": True}


def samples(host, title, reader):
    failures = 0
    attempts = 3
    while failures < attempts:
        try:
            with reader.connect(host) as cast:
                while True:
                    started = monotonic()
                    sample = asdict(reader.snapshot(cast, media=True, include_title=title))
                    sample["read_ms"] = round((monotonic() - started) * 1000)
                    failures = 0
                    yield sample
        except (OSError, ValueError, reader.PyChromecastError):
            failures += 1
            yield {"unavailable": True, "attempt": failures, "limit": attempts}


def main():
    args = options(__doc__, titles=True)
    if args.demo:
        display(["--cast-feed"], cycle(demo_samples()), 4, settings=args.display)
        return

    sys.path.insert(0, str(ROOT / "modules" / "cast_status"))
    try:
        import cast_status
    except ModuleNotFoundError:
        sys.exit("Use the Python environment from modules/cast_status/README.md for --host.")
    flags = ["--room-feed", args.denon_input] if args.denon_input else ["--cast-feed"]
    display(flags, samples(args.host, args.title, cast_status), settings=args.display)


if __name__ == "__main__":
    main()
