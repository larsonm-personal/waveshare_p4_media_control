"""Keep Android TV pairing bound to this puck, network and requester."""

import asyncio

from modules import android_tv

from ..storage.credentials import seal, unseal


class Pairing:
    """One pending PIN per puck. Never replace saved credentials on a failed attempt."""

    def __init__(self):
        self.pending = None
        self.context = None
        self.lock = asyncio.Lock()

    def cancel(self):
        if self.pending:
            self.pending.cancel()
            self.pending = None
            self.context = None

    async def begin(self, host, wifi, owner=None, check=None):
        async with self.lock:
            self.cancel()
            self.pending = await android_tv.begin_pairing(host)
            self.context = host, wifi, owner
            try:
                if check:
                    check()
            except BaseException:
                self.cancel()
                raise

    async def finish(self, host, code, wifi, owner=None):
        async with self.lock:
            if not self.pending or self.context != (host, wifi, owner):
                raise ValueError("Pairing expired or changed")
            try:
                credentials = await self.pending.finish(code)
                return {
                    "host": host,
                    "certificate": credentials.certificate,
                    "key": seal(credentials.key, "shield/" + host),
                }
            finally:
                self.cancel()


def connected(host, record):
    credentials = android_tv.Credentials(record["certificate"], unseal(record["key"], "shield/" + host))
    return android_tv.session(host, credentials)


def reading(state):
    data = state.reading()
    result = {"model": data.model or "Shield", "app_id": data.app_id or "", "revision": state.revision}
    if data.is_on is not None:
        result["on"] = data.is_on
    return result


def press(state, shown, key):
    try:
        return android_tv.press(state, shown["revision"], key, send=True) == android_tv.KeyResult.SUBMITTED
    except android_tv.ConnectionClosed:
        return False
