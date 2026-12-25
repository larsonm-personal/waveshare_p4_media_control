"""Observe power and the foreground app on a paired Android TV device."""

import argparse
import asyncio
import json
import sys
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from dataclasses import asdict, dataclass
from getpass import getpass
from pathlib import Path

from androidtvremote2 import AndroidTVRemote, CannotConnect, ConnectionClosed, InvalidAuth

PAIRING = Path(__file__).with_name(".pairing")


@dataclass(frozen=True)
class Reading:
    manufacturer: str | None
    model: str | None
    is_on: bool | None
    app_id: str | None


def client(host: str, folder: Path, *, enable_ime: bool = True) -> AndroidTVRemote:
    return AndroidTVRemote(
        "Media Puck", str(folder / "client.crt"), str(folder / "client.key"), host,
        enable_ime=enable_ime,  # Required for foreground app reports.
        enable_voice=False,
    )


def paired_client(folder: Path, *, enable_ime: bool) -> AndroidTVRemote:
    host = (folder / "host.txt").read_text(encoding="utf-8").strip()
    return client(host, folder, enable_ime=enable_ime)


@asynccontextmanager
async def connected(tv: AndroidTVRemote, changed: asyncio.Event) -> AsyncIterator[None]:
    """One session. Stop on link loss and wake any caller waiting for feedback."""
    def on_available(available: bool) -> None:
        if not available:
            tv.disconnect()  # Clears is_on and cancels the library's next attempt.
            changed.set()

    tv.add_is_available_updated_callback(on_available)
    try:
        async with asyncio.timeout(10):
            await tv.async_connect()
        # In this client, only the reconnect task emits availability callbacks.
        tv.keep_reconnecting()
        yield
    finally:
        tv.disconnect()


async def pair(host: str, folder: Path = PAIRING) -> None:
    """Only this action can create credentials or start a pairing request."""
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    tv = client(host, folder)
    try:
        await tv.async_generate_cert_if_missing()
        async with asyncio.timeout(15):
            await tv.async_start_pairing()
        code = await asyncio.to_thread(getpass, "Code shown on the TV: ")
        async with asyncio.timeout(15):
            await tv.async_finish_pairing(code.strip())
        # A cancelled pairing leaves the previous destination alone.
        (folder / "host.txt").write_text(host, encoding="utf-8")
    finally:
        tv.disconnect()


async def readings(folder: Path = PAIRING, *, watch: bool = False) -> AsyncIterator[Reading]:
    """Yield one report or follow changes until disconnected. No control commands."""
    tv = paired_client(folder, enable_ime=True)
    changed = asyncio.Event()
    power = None
    app = None

    def on_power(value: bool) -> None:
        nonlocal power, app
        power = value
        if not value:
            app = None
        changed.set()

    def on_app(value: str) -> None:
        nonlocal app
        # An app can arrive before the first power report. Ignore standby updates.
        if power is not False:
            app = value or None
            changed.set()

    tv.add_is_on_updated_callback(on_power)
    tv.add_current_app_updated_callback(on_app)
    async with connected(tv, changed):
        info = tv.device_info or {}
        if not watch and power and not app:
            # Give a late app report a chance without requiring one for power.
            changed.clear()
            try:
                await asyncio.wait_for(changed.wait(), timeout=1)
            except TimeoutError:
                pass

        previous = None
        while tv.is_on is not None:
            changed.clear()
            current = Reading(info.get("manufacturer") or None, info.get("model") or None,
                              power, app if power else None)
            if current != previous:
                yield current
                previous = current
            if not watch:
                return
            await changed.wait()
        raise ConnectionClosed("Android TV disconnected")


async def run(action: str, host: str | None, folder: Path = PAIRING) -> None:
    if action == "pair":
        await pair(host, folder)
        print("Paired. Run android_tv.py status to read the device.")
        return
    async for reading in readings(folder, watch=action == "watch"):
        print(json.dumps(asdict(reading)), flush=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("pair", help="Request a code on the TV").add_argument("host")
    commands.add_parser("status", help="Read the paired device once")
    commands.add_parser("watch", help="Follow power and app changes until disconnect")
    args = parser.parse_args()
    try:
        asyncio.run(run(args.action, getattr(args, "host", None)))
        return 0
    except KeyboardInterrupt:
        return 130
    except (FileNotFoundError, InvalidAuth):
        message = "Pairing missing or rejected. Run android_tv.py pair HOST with the TV visible."
    except (CannotConnect, ConnectionClosed, TimeoutError):
        message = "Android TV unavailable. Power and foreground app are unknown."
    except (OSError, EOFError, ValueError):
        message = "Check the pairing files, device address and console input."
    print(message, file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
