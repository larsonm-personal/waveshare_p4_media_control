"""Use the dial as a manual remote for one paired Android TV."""

import argparse
import asyncio
import json
import sys
from dataclasses import asdict

from player_pipe import ROOT, executable

sys.path.insert(0, str(ROOT))
try:
    from modules import android_tv
    from modules.android_tv.cli import load_pairing
except ModuleNotFoundError:
    sys.exit("Use the Python environment from modules/android_tv/README.md.")


async def drive(window, state, *, send=False):
    # One private pipe in each direction. A heartbeat expires a stalled reader
    # on the dial even if the current app has been idle for hours.
    result = ""
    while True:
        report = asdict(state.reading())
        report.update(revision=state.revision, live=send, result=result)
        window.stdin.write((json.dumps(report) + "\n").encode())
        await window.stdin.drain()
        result = ""
        try:
            line = await asyncio.wait_for(window.stdout.readline(), timeout=0.5)
        except TimeoutError:
            continue
        if not line:
            return
        revision, action = line.decode("ascii").split()
        result = android_tv.press(state, int(revision), action, send=send).value


async def run(send, denon_input=None):
    command = [executable(), "--shield-feed"]
    if denon_input is not None:
        command.append(denon_input)
    async with android_tv.session(*load_pairing()) as state:
        window = await asyncio.create_subprocess_exec(
            *command, stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE
        )
        try:
            await drive(window, state, send=send)
        except (BrokenPipeError, ConnectionResetError):
            pass  # The dial closed just as a status update went out.
        except asyncio.CancelledError:
            if window.returncode is None:
                window.terminate()
            raise
        finally:
            window.stdin.close()
            await window.wait()


def main():
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument(
        "--paired", action="store_true", required=True, help="Open the dial with the saved Android TV pairing"
    )
    cli.add_argument(
        "--send", action="store_true", help="Send short keys to the paired device. Default is preview only."
    )
    cli.add_argument(
        "--denon-input", metavar="INPUT", help="Check this exact Denon main-zone input before each key"
    )
    args = cli.parse_args()
    if args.denon_input is not None and not args.denon_input.strip():
        cli.error("--denon-input requires an exact input label.")
    try:
        asyncio.run(run(args.send, args.denon_input))
    except (FileNotFoundError, android_tv.InvalidAuth):
        sys.exit("Pair first with python -m modules.android_tv.cli pair HOST while the display is visible.")
    except (android_tv.CannotConnect, android_tv.ConnectionClosed, TimeoutError, OSError, ValueError):
        sys.exit("Remote disconnected. Check the TV before trying another key.")
    except KeyboardInterrupt:
        sys.exit(130)


if __name__ == "__main__":
    main()
