"""Display one HEOS player's playback on the Windows dial. Read only."""

import asyncio
import sys
from dataclasses import asdict
from itertools import cycle
from time import monotonic

from player_pipe import ROOT, display, executable, options, send


def demo_samples():
    track = {
        "model": "Sample AVR",
        "media_type": "song",
        "source_id": 1024,
        "title": "Evening Walk",
        "artist": "Sample Artist",
        "duration_ms": 235000,
    }
    yield {"demo": True, "playback": dict(track, state="PLAYING", position_ms=94000)}
    yield {"demo": True, "playback": dict(track, state="PAUSED", position_ms=96000)}
    yield {
        "demo": True,
        "playback": {
            "model": "Sample AVR",
            "state": "PLAYING",
            "media_type": "station",
            "source_id": 3,
            "title": "Community Radio",
        },
    }
    yield {"demo": True, "playback": {"model": "Sample AVR", "state": "STOPPED"}}
    yield {"demo": True, "unavailable": True}


async def follow(args, reader):
    command = [executable(), "--heos-feed"]
    if args.denon_input:
        command.append(args.denon_input)
    elif args.display:
        command.extend(["--display", args.display])

    window = None
    started = monotonic()
    try:
        async with reader.connected(args.host) as client:
            player = reader.select(client, args.player_id)
            window = await asyncio.create_subprocess_exec(*command, stdin=asyncio.subprocess.PIPE)
            async for report in reader.observe(client, player, include_title=args.title):
                # Include the wait for an event so a report spanning a change
                # of receiver input cannot populate the new route.
                elapsed = round((monotonic() - started) * 1000)
                try:
                    send(window, {"playback": asdict(report), "read_ms": elapsed})
                    await window.stdin.drain()
                except (BrokenPipeError, ConnectionResetError):
                    break  # The dial closed during a read.
                started = monotonic()
    except asyncio.CancelledError:
        if window and window.returncode is None:
            window.terminate()
        raise
    finally:
        # Release HEOS first. The Denon monitor can stay open independently.
        if window:
            window.stdin.close()
            await window.wait()


def main():
    args = options(__doc__, titles=True, player_id=True)
    if args.demo:
        display(["--heos-feed"], cycle(demo_samples()), 4, settings=args.display)
        return
    sys.path.insert(0, str(ROOT / "modules" / "heos"))
    try:
        import heos_status
    except ModuleNotFoundError:
        sys.exit("Use the Python environment from modules/heos/README.md for --host.")
    try:
        asyncio.run(follow(args, heos_status))
    except heos_status.PlayerSelectionError as error:
        sys.exit(str(error))
    except (heos_status.HeosError, OSError, KeyError, ValueError):
        sys.exit("HEOS unavailable. Check the selected player and its network connection.")
    except KeyboardInterrupt:
        sys.exit(130)


if __name__ == "__main__":
    main()
