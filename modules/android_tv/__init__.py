"""Android TV Remote v2 pairing, observation and explicit one-shot controls."""

from androidtvremote2 import CannotConnect, ConnectionClosed, InvalidAuth

from .android_tv import Credentials, Pairing, Reading, Session, begin_pairing, readings, session
from .remote_keys import Result as KeyResult
from .remote_keys import press
from .wake import Result as WakeResult
from .wake import wake

__all__ = [
    "CannotConnect",
    "ConnectionClosed",
    "Credentials",
    "InvalidAuth",
    "KeyResult",
    "Pairing",
    "Reading",
    "Session",
    "WakeResult",
    "begin_pairing",
    "press",
    "readings",
    "session",
    "wake",
]
