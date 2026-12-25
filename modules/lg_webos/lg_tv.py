"""Small read-only view of a paired LG TV using aiowebostv."""

import argparse
import asyncio
import json
import sys
from contextlib import asynccontextmanager
from dataclasses import asdict, dataclass
from pathlib import Path

from aiowebostv import WebOsClient, WebOsTvConnectionError, WebOsTvPairError

PAIRING = Path(__file__).with_name("tv.local.json")


@dataclass(frozen=True)
class Reading:
    model: str | None
    power: str | None
    app_id: str | None = None
    app_title: str | None = None
    input_id: str | None = None
    input_label: str | None = None
    sound_output: str | None = None


def snapshot(tv: WebOsClient) -> Reading:
    """Use the TV's input table. An app ID by itself doesn't identify a port."""
    state = tv.tv_state
    model = tv.tv_info.system.get("modelName")
    power = state.power_state.get("state")
    if not state.is_on:
        return Reading(model, power)  # Ignore retained input details on standby.
    app_id = state.current_app_id
    app = state.apps.get(app_id, {})
    port = state.inputs.get(app_id, {})
    return Reading(model, power, app_id, app.get("title"), port.get("id"),
                   port.get("label"), state.sound_output)


@asynccontextmanager
async def session(host: str, client_key: str | None):
    """One direct connection. Only explicit pairing supplies a null key."""
    tv = WebOsClient(host, client_key)
    try:
        async with asyncio.timeout(150 if client_key is None else 12):
            if not await tv.connect():
                raise WebOsTvConnectionError("Connection stopped")
        yield tv
    finally:
        await tv.disconnect()


async def pair(host: str, path: Path) -> None:
    async with session(host, None) as tv:
        if not tv.client_key:
            raise WebOsTvPairError("No client key")
        data = {"host": host, "client_key": tv.client_key}
        temporary = path.with_suffix(".json.tmp")
        temporary.write_text(json.dumps(data), encoding="utf-8")
        temporary.replace(path)


async def observe(path: Path, watch: bool) -> None:
    if not path.exists():
        raise ValueError("No TV paired. Run lg_tv.py pair HOST first.")
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or not all(
        isinstance(data.get(k), str) and data[k].strip() for k in ("host", "client_key")
    ):
        raise ValueError("Invalid TV pairing file. Run lg_tv.py pair HOST again.")

    async with session(data["host"], data["client_key"]) as tv:
        # The library subscribes on connect. Only sample its local state here.
        last = None
        while tv.is_connected():
            reading = snapshot(tv)
            if reading != last:
                print(json.dumps(asdict(reading)), flush=True)
                last = reading
            if not watch:
                return
            await asyncio.sleep(0.25)
        raise WebOsTvConnectionError("Connection closed")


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
            asyncio.run(pair(args.host, PAIRING))
            print("TV paired. Run lg_tv.py status to read it.")
        else:
            asyncio.run(observe(PAIRING, args.action == "watch"))
        return 0
    except KeyboardInterrupt:
        return 130
    except WebOsTvPairError:
        message = "Pairing rejected or expired. Run lg_tv.py pair HOST to try again."
    except (TimeoutError, WebOsTvConnectionError):
        message = "TV connection unavailable. Power is unknown."
    except (OSError, ValueError) as error:
        message = str(error)
    print(message, file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
