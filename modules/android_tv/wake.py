"""Preview or send a single wake key to a paired Android TV device."""

import asyncio
from enum import Enum

from androidtvremote2 import ConnectionClosed

from .android_tv import Credentials, session


class Result(Enum):
    PREVIEW = "Device reports asleep. No key sent."
    ALREADY_ON = "Device already reports on. No key sent."
    CONFIRMED = "Android TV reported on after the wake request."
    UNCONFIRMED = "Wake requested. No confirmation. Check status before trying again."


async def wake(
    host: str, credentials: Credentials, *, send: bool = False, confirmation_timeout: float = 8
) -> Result:
    """Use one fresh Android power report and allow at most one key per call."""
    async with session(host, credentials, enable_ime=False) as state:
        tv = state.tv
        if tv.is_on is True:
            return Result.ALREADY_ON
        if tv.is_on is not False:
            raise ConnectionClosed("Power unknown")
        if not send:
            return Result.PREVIEW

        # The client queues a key immediately. Only a subsequent power report
        # can confirm that the device reached the requested state.
        state.changed.clear()
        tv.send_key_command("WAKEUP")
        try:
            async with asyncio.timeout(confirmation_timeout):
                while tv.is_on is False:
                    await state.changed.wait()
                    state.changed.clear()
        except TimeoutError:
            return Result.UNCONFIRMED
        return Result.CONFIRMED if tv.is_on is True else Result.UNCONFIRMED
