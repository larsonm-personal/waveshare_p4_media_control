"""Compare a paired LG's selected input with the Denon main zone, read only."""

import argparse
import asyncio
import subprocess
import sys
from contextlib import aclosing
from dataclasses import asdict

from player_pipe import ROOT, executable, send

sys.path.insert(0, str(ROOT))
try:
    from aiowebostv import WebOsTvConnectionError, WebOsTvPairError

    from modules.lg_webos.cli import PAIRING, readings
except ModuleNotFoundError:
    sys.exit("Use the Python environment from modules/lg_webos/README.md.")


async def forward(window, pairing=PAIRING):
    # Limit connection attempts over the lifetime of this window, even if a
    # flaky TV keeps reconnecting for just long enough to report one sample.
    attempts = 3
    for attempt in range(1, attempts + 1):
        if window.poll() is not None:
            return
        try:
            async with aclosing(readings(pairing, interval=1)) as reports:
                async for reading in reports:
                    if window.poll() is not None:
                        return
                    send(window, asdict(reading))
        except (TimeoutError, WebOsTvConnectionError):
            send(window, {"unavailable": True})
            if attempt < attempts:
                await asyncio.sleep(2)
    print(f"LG unavailable after {attempts} attempts. Reopen the viewer to retry.", file=sys.stderr)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument(
        "--paired",
        action="store_true",
        required=True,
        help="Read the saved TV and the receiver in config.local.json",
    )
    cli.parse_args()
    with subprocess.Popen([executable(), "--tv-feed"], stdin=subprocess.PIPE, bufsize=0) as window:
        try:
            asyncio.run(forward(window))
        except BrokenPipeError:
            pass  # The window closed during a report.
        except WebOsTvPairError:
            print(
                "LG pairing rejected. Use python -m modules.lg_webos.cli pair HOST to pair again.",
                file=sys.stderr,
            )
        except (ValueError, OSError) as error:
            print(error, file=sys.stderr)
        except KeyboardInterrupt:
            window.terminate()
        # Popen closes the TV pipe and waits. The receiver keeps its own connection.


if __name__ == "__main__":
    main()
