"""Pair, observe or explicitly wake the Android TV saved by this CLI."""

import argparse
import asyncio
import json
import sys
from dataclasses import asdict
from getpass import getpass
from pathlib import Path

from . import (
    CannotConnect,
    ConnectionClosed,
    Credentials,
    InvalidAuth,
    WakeResult,
    begin_pairing,
    readings,
    wake,
)

PAIRING = Path(__file__).with_name(".pairing")


def load_pairing(folder: Path = PAIRING) -> tuple[str, Credentials]:
    host = (folder / "host.txt").read_text(encoding="utf-8").strip()
    return host, Credentials.read(folder)


def save_pairing(host: str, credentials: Credentials, folder: Path) -> None:
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    credentials.write(folder)
    (folder / "host.txt").write_text(host, encoding="utf-8")


async def pair(host: str, folder: Path = PAIRING) -> None:
    attempt = await begin_pairing(host)
    try:
        code = await asyncio.to_thread(getpass, "Code shown on the TV: ")
        credentials = await attempt.finish(code)
    finally:
        attempt.cancel()
    await asyncio.to_thread(save_pairing, host, credentials, folder)


async def run(action: str, host: str | None, folder: Path = PAIRING, *, send: bool = False) -> int:
    if action == "pair":
        await pair(host, folder)
        print("Paired. Run the status command to read the device.")
        return 0
    saved_host, credentials = load_pairing(folder)
    if action == "wake":
        result = await wake(saved_host, credentials, send=send)
        print(result.value)
        if result == WakeResult.PREVIEW:
            print("Run wake --send to request wake.")
        return 1 if result == WakeResult.UNCONFIRMED else 0
    async for reading in readings(saved_host, credentials, watch=action == "watch"):
        print(json.dumps(asdict(reading)), flush=True)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("pair", help="Request a code on the TV").add_argument("host")
    commands.add_parser("status", help="Read the paired device once")
    commands.add_parser("watch", help="Follow power and app changes until disconnect")
    commands.add_parser("wake", help="Preview a wake request", allow_abbrev=False).add_argument(
        "--send", action="store_true", help="Send WAKEUP only if Android TV reports asleep"
    )
    parser.set_defaults(host=None, send=False)
    args = parser.parse_args()
    try:
        return asyncio.run(run(args.action, args.host, send=args.send))
    except KeyboardInterrupt:
        return 130
    except (FileNotFoundError, InvalidAuth):
        message = "Pairing missing or rejected. Run the pair HOST command with the TV visible."
    except (CannotConnect, ConnectionClosed, TimeoutError):
        message = "Android TV unavailable. Power and foreground app are unknown."
    except (OSError, EOFError, ValueError):
        message = "Check the pairing files, device address and console input."
    print(message, file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
