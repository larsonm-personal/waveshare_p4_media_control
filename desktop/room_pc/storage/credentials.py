"""Windows DPAPI protection for per-user secrets."""

import base64
import ctypes as c
from ctypes import wintypes as w

from modules.ha_client import valid_token

from ..errors import SettingsError


class Blob(c.Structure):
    _fields_ = [("size", w.DWORD), ("data", c.c_void_p)]

    @classmethod
    def wrap(cls, data):
        return cls(len(data), c.cast(c.create_string_buffer(data), c.c_void_p))


def dpapi(data, purpose, *, open_record=False):
    """Use current-user DPAPI with purpose and destination bound to each record."""
    cipher = c.WinDLL("crypt32", use_last_error=True)
    transform = cipher.CryptUnprotectData if open_record else cipher.CryptProtectData
    output = Blob()
    source, entropy = Blob.wrap(data), Blob.wrap(("MediaPuck/" + purpose).encode())
    if not transform(c.byref(source), None, c.byref(entropy), None, None, 1, c.byref(output)):
        raise c.WinError(c.get_last_error())
    try:
        return c.string_at(output.data, output.size)
    finally:
        c.windll.kernel32.LocalFree(c.c_void_p(output.data))


def seal(value, purpose):
    return base64.b64encode(dpapi(value.encode(), purpose)).decode("ascii")


def unseal(record, purpose):
    return dpapi(base64.b64decode(record, validate=True), purpose, open_record=True).decode()


def token_entry(value):
    """An empty field requests reuse. A prefix alone is an invalid replacement."""
    if value == "":
        return ""
    if isinstance(value, str):
        token = value.removeprefix("plain:")
        if valid_token(token):
            return token
    raise SettingsError("Check the Home Assistant token. Use up to 1024 letters, digits or . _ ~ -")
