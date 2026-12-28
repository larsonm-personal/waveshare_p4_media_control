"""Explicit webOS pairing and controls on one subscribed connection."""

import asyncio
import re
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from dataclasses import dataclass, field
from typing import Literal

from aiohttp import ClientSession, ClientWebSocketResponse
from aiowebostv import WebOsClient, WebOsTvConnectionError, WebOsTvError, WebOsTvPairError

from . import picture

_KEYS = {
    "up": "UP",
    "down": "DOWN",
    "left": "LEFT",
    "right": "RIGHT",
    "select": "ENTER",
    "home": "HOME",
    "back": "BACK",
    "settings": "QMENU",
    "channel_up": "CHANNELUP",
    "channel_down": "CHANNELDOWN",
    "guide": "GUIDE",
    "home_hub": "INPUT_HUB",
    "netflix": "NETFLIX",
    "prime": "AMAZON",
    "more": "SCREEN_REMOTE",
    "tv_cc": "CC",
    "info": "INFO",
    "exit": "EXIT",
    "play": "PLAY",
    "pause": "PAUSE",
    "stop": "STOP",
    "rewind": "REWIND",
    "forward": "FASTFORWARD",
    **{color: color.upper() for color in ("red", "green", "yellow", "blue")},
    **{str(i): str(i) for i in range(10)},
}
# One vertical wheel step. The directional ring and wheel click remain buttons.
_WHEEL = {"wheel_up": -1, "wheel_down": 1}


@dataclass(frozen=True)
class Reading:
    model: str | None
    power: str | None
    on: bool | None
    app_id: str | None = None
    app_title: str | None = None
    input_id: str | None = None
    input_label: str | None = None
    sound_output: str | None = None


@dataclass(frozen=True)
class Pairing:
    reading: Reading
    client_key: str = field(repr=False)


@dataclass(frozen=True)
class PictureReport:
    source: dict[str, str | None]
    settings: dict


class PictureError(Exception):
    """An invalid request or a change that makes a picture reading unusable."""


class Session:
    """Read local subscription state and send explicit requests to one TV."""

    def __init__(self, tv: WebOsClient):
        self._tv = tv

    @property
    def connected(self) -> bool:
        return self._tv.is_connected()

    def snapshot(self) -> Reading:
        """Match the foreground app to the input table. Ignore retained inputs in standby."""
        state = self._tv.tv_state
        model = self._tv.tv_info.system.get("modelName")
        power = state.power_state.get("state")
        if not state.is_on:
            return Reading(model, power, False if power else None)
        app_id = state.current_app_id
        app = state.apps.get(app_id, {})
        port = state.inputs.get(app_id, {})
        return Reading(
            model,
            power,
            True,
            app_id,
            app.get("title"),
            port.get("id"),
            port.get("label"),
            state.sound_output,
        )

    @property
    def available_keys(self):
        return (*_KEYS, *_WHEEL) if self.connected and self._tv.tv_state.is_on else ()

    @property
    def inputs(self) -> dict[str, str]:
        """External input IDs and their display labels on this connection."""
        if not self.connected or not self._tv.tv_state.is_on:
            return {}
        ports = {}
        for port in self._tv.tv_state.inputs.values():
            name = port.get("id")
            if isinstance(name, str) and re.fullmatch(r"[A-Za-z0-9_-]{1,64}", name):
                label = port.get("label")
                ports[name] = label if isinstance(label, str) and label else name
        return ports

    async def select_input(self, port: str) -> Literal["unavailable", "unchanged", "confirmed", "uncertain"]:
        """Send once and wait for the subscribed foreground app to match the port."""
        if port not in self.inputs:
            return "unavailable"
        if self.snapshot().input_id == port:
            return "unchanged"
        try:
            async with asyncio.timeout(3):
                await self._tv.set_input(port)
                while self.connected and self._tv.tv_state.is_on:
                    if self.snapshot().input_id == port:
                        return "confirmed"
                    await asyncio.sleep(0.1)
        except (WebOsTvError, TimeoutError, OSError):
            return "uncertain"
        return "uncertain"

    async def press(self, key: str) -> bool:
        """True means submitted once. Never wake, reconnect or replay a key."""
        if key not in self.available_keys:
            return False
        try:
            async with asyncio.timeout(4):
                if key in _WHEEL:
                    await self._tv.scroll(0, _WHEEL[key])
                else:
                    await self._tv.button(_KEYS[key])
        except WebOsTvError as error:
            raise ConnectionError("TV button delivery is uncertain.") from error
        return True

    def _picture_source(self) -> dict[str, str | None]:
        if not self.connected or not self._tv.tv_state.is_on or not self._tv.tv_state.is_screen_on:
            raise PictureError("Turn on the LG and wait for a live input or app.")
        view = self.snapshot()
        if not (view.input_id or view.app_id):
            raise PictureError("Wait for the LG to report a source before taking a reading.")
        return {"model": view.model, "input": view.input_id, "app": view.app_id, "sound": view.sound_output}

    async def picture(self, group: str) -> PictureReport:
        """Only accept settings from the same active source before and after the read."""
        if not isinstance(group, str) or group not in picture.GROUPS:
            raise PictureError("Choose a picture setting group.")
        source = self._picture_source()
        settings = await picture.read(self._tv, group)
        if self._picture_source() != source:
            raise PictureError("The LG source changed during this reading. Check the input and try again.")
        return PictureReport(source, settings)


class _RemoteSocket(ClientWebSocketResponse):
    """Identify the remote in webOS hello, before the TV asks for approval."""

    async def send_json(self, data, *args, **kwargs):
        # aiowebostv sends an empty hello. Keep registration and the saved key
        # entirely with the library, including its fallback on newer TVs.
        if data.get("type") == "hello":
            payload = {**data["payload"], "appName": "Media Puck", "deviceModel": "Media Puck"}
            data = {**data, "payload": payload}
        await super().send_json(data, *args, **kwargs)


@asynccontextmanager
async def _connection(host: str, key: str | None) -> AsyncIterator[WebOsClient]:
    async with ClientSession(ws_response_class=_RemoteSocket) as client:
        tv = WebOsClient(host, key, client_session=client)
        try:
            async with asyncio.timeout(150 if key is None else 12):
                if not await tv.connect():
                    raise WebOsTvConnectionError("Connection stopped")
            yield tv
        finally:
            # The library shares a background task even if connect() was cancelled.
            await tv.disconnect()


async def pair(host: str) -> Pairing:
    """Request TV approval once. Return the proposed key and reading without saving either."""
    async with _connection(host, None) as tv:
        if not tv.client_key:
            raise WebOsTvPairError("No client key")
        return Pairing(Session(tv).snapshot(), tv.client_key)


@asynccontextmanager
async def session(host: str, client_key: str) -> AsyncIterator[Session]:
    """Open a saved connection. Only pair() may start a new registration."""
    if not client_key or not client_key.strip():
        raise ValueError("A saved TV key is required.")
    async with _connection(host, client_key) as tv:
        yield Session(tv)
