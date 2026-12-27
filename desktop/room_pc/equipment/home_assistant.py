"""Apply room authorization, open origin-bound credentials and translate client errors."""

from urllib.parse import urlsplit

from modules import ha_client

from ..addresses import address, check_origin
from ..errors import Problem, SettingsError, Unauthorized
from ..storage.credentials import token_entry, unseal


def enrollment(form, wifi, saved, owner):
    origin = check_origin(form["origin"], wifi.network, form.get("allow_http") is True)
    try:
        token = token_entry(form["token"])
    except SettingsError as error:
        raise Problem(str(error)) from None
    if owner is not None:
        # A remote setup session must supply its own credential for a LAN server.
        address(urlsplit(origin).hostname, wifi.network)
        if not token:
            raise Problem("Paste a new Home Assistant token to pair from Webmin.")
    if not token:
        if not saved or origin != saved["origin"]:
            raise Problem("Enter a token for this server. The saved token stays at its original address.")
        token = unseal(saved["token"], "ha/" + origin)
    return origin, token


def saved_access(account, wifi):
    # HTTP consent was granted during pairing. Check the subnet again on every use.
    origin = check_origin(account["origin"], wifi.network, allow_http=True)
    return origin, unseal(account["token"], "ha/" + origin)


async def request(operation):
    try:
        return await operation
    except ha_client.AccessDenied as error:
        raise Unauthorized(str(error)) from None
    except ha_client.Error as error:
        raise Problem(str(error)) from None
