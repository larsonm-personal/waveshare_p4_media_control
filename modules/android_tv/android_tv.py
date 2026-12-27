"""Pair and observe one Android TV. The caller decides where credentials live."""

import asyncio
import re
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager, suppress
from dataclasses import dataclass, field
from itertools import count
from pathlib import Path
from tempfile import TemporaryDirectory

from androidtvremote2 import AndroidTVRemote, ConnectionClosed


@dataclass(frozen=True)
class Credentials:
    certificate: str = field(repr=False)
    key: str = field(repr=False)

    @classmethod
    def read(cls, folder: Path) -> "Credentials":
        return cls((folder / "client.crt").read_text("ascii"), (folder / "client.key").read_text("ascii"))

    def write(self, folder: Path) -> None:
        (folder / "client.crt").write_text(self.certificate, "ascii")
        (folder / "client.key").write_text(self.key, "ascii")


def client(host: str, folder: Path, *, name: str = "Media Puck", enable_ime: bool = True) -> AndroidTVRemote:
    return AndroidTVRemote(
        name,
        str(folder / "client.crt"),
        str(folder / "client.key"),
        host,
        enable_ime=enable_ime,  # Required for foreground app reports.
        enable_voice=False,
    )


class Pairing:
    """A single TV prompt. Finish once or cancel when the caller closes the prompt."""

    def __init__(self, tv: AndroidTVRemote, folder: TemporaryDirectory):
        self._tv = tv
        self._folder = folder
        self._submitted = False

    def cancel(self) -> None:
        if self._tv is not None:
            self._tv.disconnect()
            self._tv = None
            self._folder.cleanup()

    async def finish(self, code: str) -> Credentials:
        if self._tv is None or self._submitted:
            raise ValueError("Pairing expired or changed")
        self._submitted = True
        try:
            code = code.strip()
            if not re.fullmatch("[0-9A-Fa-f]{6}", code):
                raise ValueError("Expected six hexadecimal digits")
            async with asyncio.timeout(15):
                await self._tv.async_finish_pairing(code.upper())
            if self._tv is None:
                raise ValueError("Pairing cancelled")
            return Credentials.read(Path(self._folder.name))
        finally:
            self.cancel()


async def begin_pairing(host: str, *, name: str = "Media Puck") -> Pairing:
    """Open a fresh connection. The caller owns the deadline for entering the code."""
    folder = TemporaryDirectory()
    tv = client(host, Path(folder.name), name=name)
    attempt = Pairing(tv, folder)
    try:
        async with asyncio.timeout(15):
            await tv.async_generate_cert_if_missing()
            await tv.async_start_pairing()
        return attempt
    except BaseException:
        attempt.cancel()
        raise


@dataclass(frozen=True)
class Reading:
    manufacturer: str | None
    model: str | None
    is_on: bool | None
    app_id: str | None


# A new connection can report precisely the same power and app as the old one.
_revisions = count(1)


class Session:
    """Power and foreground app for one connection, shared by the observer and remote."""

    def __init__(self, tv: AndroidTVRemote):
        self.tv = tv
        self.power = None
        self.app = None
        self.revision = next(_revisions)
        self.changed = asyncio.Event()
        tv.add_is_available_updated_callback(self._available)
        tv.add_is_on_updated_callback(self._power)
        tv.add_current_app_updated_callback(self._app)

    def _available(self, available: bool) -> None:
        if not available:
            self.tv.disconnect()  # Clear is_on and cancel the library's next attempt.
            self.changed.set()

    def _power(self, value: bool) -> None:
        if self.power != value:
            self.power = value
            if not value:
                self.app = None
            self.revision = next(_revisions)
            self.changed.set()

    def _app(self, value: str) -> None:
        # A package can precede the initial power report. Ignore retained standby data.
        if self.power is not False and (value or None) != self.app:
            self.app = value or None
            self.revision = next(_revisions)
            self.changed.set()

    def reading(self) -> Reading:
        if self.tv.is_on is None:
            raise ConnectionClosed("Android TV disconnected")
        info = self.tv.device_info or {}
        return Reading(
            info.get("manufacturer") or None,
            info.get("model") or None,
            self.power,
            self.app if self.power else None,
        )


@asynccontextmanager
async def session(host: str, credentials: Credentials, *, enable_ime: bool = True) -> AsyncIterator[Session]:
    """One connection. The upstream TLS client only needs files during setup."""
    with TemporaryDirectory() as directory:
        folder = Path(directory)
        credentials.write(folder)
        state = Session(client(host, folder, enable_ime=enable_ime))
        try:
            async with asyncio.timeout(10):
                await state.tv.async_connect()
        except BaseException:
            state.tv.disconnect()
            raise

    try:
        # Only the reconnect task emits availability callbacks. Stop on first loss.
        state.tv.keep_reconnecting()
        yield state
    finally:
        state.tv.disconnect()


async def readings(host: str, credentials: Credentials, *, watch: bool = False) -> AsyncIterator[Reading]:
    """Yield one report or follow changes until disconnected. No control commands."""
    async with session(host, credentials) as state:
        if not watch and state.power and not state.app:
            # Give a late app report a chance without requiring one for power.
            state.changed.clear()
            with suppress(TimeoutError):
                await asyncio.wait_for(state.changed.wait(), timeout=1)

        previous = None
        while True:
            state.changed.clear()
            current = state.reading()
            if current != previous:
                yield current
                previous = current
            if not watch:
                return
            await state.changed.wait()
