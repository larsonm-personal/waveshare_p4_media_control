"""Preview or send a single wake key to the paired Android TV device."""

import argparse
import asyncio
import sys
from enum import Enum
from pathlib import Path

from androidtvremote2 import CannotConnect, ConnectionClosed, InvalidAuth

from android_tv import PAIRING, connected, paired_client


class Result(Enum):
    PREVIEW = "Device reports asleep. Run wake.py --send to request wake."
    ALREADY_ON = "Device already reports on. No key sent."
    CONFIRMED = "Android TV reported on after the wake request."
    UNCONFIRMED = "Wake requested. No confirmation. Check status before trying again."


async def wake(folder: Path = PAIRING, *, send: bool = False, timeout: float = 8) -> Result:
    """Use one fresh Android power report and allow at most one key per call."""
    tv = paired_client(folder, enable_ime=False)
    changed = asyncio.Event()
    async with connected(tv, changed):
        if tv.is_on is True:
            return Result.ALREADY_ON
        if tv.is_on is not False:
            raise ConnectionClosed("Power unknown")
        if not send:
            return Result.PREVIEW

        # The client queues a key immediately. Only a subsequent power report
        # can confirm that the device reached the requested state.
        tv.add_is_on_updated_callback(lambda _: changed.set())
        tv.send_key_command("WAKEUP")
        try:
            async with asyncio.timeout(timeout):
                while tv.is_on is False:
                    await changed.wait()
                    changed.clear()
        except TimeoutError:
            return Result.UNCONFIRMED
        return Result.CONFIRMED if tv.is_on is True else Result.UNCONFIRMED


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--send", action="store_true", help="Send WAKEUP only if Android TV reports asleep")
    args = parser.parse_args()
    try:
        result = asyncio.run(wake(send=args.send))
    except KeyboardInterrupt:
        return 130
    except (FileNotFoundError, InvalidAuth):
        print("Pair first with android_tv.py pair HOST while the display is visible.", file=sys.stderr)
        return 1
    except (CannotConnect, ConnectionClosed, TimeoutError, OSError, ValueError):
        print("No reliable Android TV connection. Power is unknown.", file=sys.stderr)
        return 1
    print(result.value)
    return 1 if result == Result.UNCONFIRMED else 0


if __name__ == "__main__":
    sys.exit(main())
