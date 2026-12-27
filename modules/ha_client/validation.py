"""Home Assistant request fields shared by enrollment and the REST client."""

import re
from urllib.parse import urlsplit

MAX_TOKEN_BYTES = 1024


def valid_token(value):
    return (
        isinstance(value, str)
        and 1 <= len(value) <= MAX_TOKEN_BYTES
        and re.fullmatch(r"[A-Za-z0-9_.~-]+", value) is not None
    )


def normalize_origin(value):
    """Check syntax only. The caller authorizes the destination and transport."""
    if (
        not isinstance(value, str)
        or not re.fullmatch(r"https?://[a-zA-Z0-9][a-zA-Z0-9.-]*(?::[0-9]{1,5})?/?", value)
        or urlsplit(value).port == 0
    ):
        raise ValueError("Expected a Home Assistant origin")
    return value.removesuffix("/")


def valid_id(entity):
    return (
        isinstance(entity, str)
        and len(entity) <= 128
        and re.fullmatch(r"(switch|light)\.[a-z0-9_]+", entity) is not None
    )


def valid_scene_id(entity):
    return (
        isinstance(entity, str)
        and len(entity) <= 128
        and re.fullmatch(r"scene\.[a-z0-9_]+", entity) is not None
    )
