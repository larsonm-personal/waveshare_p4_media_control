"""One short key to one selected Android TV. No automatic retries."""

from enum import Enum
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from .android_tv import Session

NAVIGATION = {
    "up": "DPAD_UP",
    "down": "DPAD_DOWN",
    "left": "DPAD_LEFT",
    "right": "DPAD_RIGHT",
    "select": "DPAD_CENTER",
    "back": "BACK",
    "home": "HOME",
    "settings": "SETTINGS",
}
# These keys need a foreground app. It decides how to handle each press.
WITH_APP = {
    **NAVIGATION,
    "app_menu": "MENU",
    "captions_toggle": "CAPTIONS",
    "toggle": "MEDIA_PLAY_PAUSE",
    "forward": "MEDIA_FAST_FORWARD",
    "rewind": "MEDIA_REWIND",
    "play": "MEDIA_PLAY",
    "pause": "MEDIA_PAUSE",
    "previous": "MEDIA_PREVIOUS",
    "next": "MEDIA_NEXT",
}


class Result(Enum):
    PREVIEW = "Preview only"
    SUBMITTED = "Key submitted"
    CHANGED = "Screen changed"
    UNAVAILABLE = "Key unavailable"


def available_keys(app_id: str | None):
    """Logical keys for an awake player's displayed app. Recheck the session at send time."""
    return tuple(WITH_APP if app_id else NAVIGATION)


def press(state: "Session", revision: int, action: str, *, send: bool = False) -> Result:
    """Use the revision shown when pressed. A changed app or power cancels that tap."""
    current = state.reading()
    if state.revision != revision:
        return Result.CHANGED
    keys = WITH_APP if current.app_id else NAVIGATION
    command = keys.get(action)
    if not current.is_on or not command:
        return Result.UNAVAILABLE
    if not send:
        return Result.PREVIEW
    # No await between the state check and the single, short press.
    state.tv.send_key_command(command)
    return Result.SUBMITTED
