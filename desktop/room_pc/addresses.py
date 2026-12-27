"""Check device addresses against the Wi-Fi network selected by the host."""

import ipaddress
from urllib.parse import urlsplit

from modules.ha_client import normalize_origin

from .errors import Problem


def address(value, network):
    try:
        ip = ipaddress.IPv4Address(value)
    except ValueError:
        raise Problem("Use the device's IPv4 address.") from None
    if ip not in network or ip.is_loopback or ip in (network.network_address, network.broadcast_address):
        raise Problem("Choose a device on the configured Wi-Fi subnet.")
    return str(ip)


def check_origin(url, network, allow_http=False):
    try:
        origin = normalize_origin(url)
    except ValueError:
        raise Problem("Enter only the Home Assistant origin, including the scheme and port.") from None
    if origin.startswith("http://"):
        if not allow_http:
            raise Problem("Use HTTPS or explicitly allow unencrypted HTTP to this LAN address.")
        address(urlsplit(origin).hostname, network)
    return origin
