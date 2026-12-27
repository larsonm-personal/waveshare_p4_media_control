"""Pair a TV or print its state using a local, standalone pairing file."""

import argparse
import asyncio
import json
import sys
from contextlib import aclosing
from dataclasses import asdict
from pathlib import Path

from aiowebostv import WebOsTvConnectionError, WebOsTvPairError

from . import pair, session

PAIRING = Path(__file__).with_name("tv.local.json")


async def save_pairing(host: str, path: Path) -> None:
    candidate = await pair(host)
    data = {"host": host, "client_key": candidate.client_key}
    temporary = path.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(data), encoding="utf-8")
    temporary.replace(path)


async def readings(path: Path = PAIRING, *, interval: float = 0.25):
    """Sample the subscribed client's local state until the saved session drops."""
    try:
        data = json.loads(await asyncio.to_thread(path.read_text, encoding="utf-8"))
    except FileNotFoundError:
        raise ValueError("No TV paired. Run python -m lg_webos.cli pair HOST first.") from None
    if not isinstance(data, dict) or not all(
        isinstance(data.get(k), str) and data[k].strip() for k in ("host", "client_key")
    ):
        raise ValueError("Invalid TV pairing file. Run python -m lg_webos.cli pair HOST again.")

    async with session(data["host"], data["client_key"]) as tv:
        while tv.connected:
            yield tv.snapshot()
            await asyncio.sleep(interval)
        raise WebOsTvConnectionError("Connection closed")


async def observe(path: Path, watch: bool) -> None:
    last = None
    async with aclosing(readings(path)) as reports:
        async for reading in reports:
            if reading != last:
                print(json.dumps(asdict(reading)), flush=True)
                last = reading
            if not watch:
                return


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("pair", help="Request approval on the TV").add_argument("host")
    actions.add_parser("status", help="Read the paired TV once")
    actions.add_parser("watch", help="Show source changes until Ctrl+C or disconnect")
    args = parser.parse_args()
    try:
        if args.action == "pair":
            print("Accept the pairing request on the TV.", file=sys.stderr)
            asyncio.run(save_pairing(args.host, PAIRING))
            print("TV paired. Run python -m lg_webos.cli status to read it.")
        else:
            asyncio.run(observe(PAIRING, args.action == "watch"))
        return 0
    except KeyboardInterrupt:
        return 130
    except WebOsTvPairError:
        message = "Pairing rejected or expired. Run python -m lg_webos.cli pair HOST to try again."
    except (TimeoutError, WebOsTvConnectionError):
        message = "TV connection unavailable. Power is unknown."
    except (OSError, ValueError) as error:
        message = str(error)
    print(message, file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
