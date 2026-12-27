"""Read-only service discovery on the configured Wi-Fi. No account keys or pairing."""

import asyncio
import ipaddress
import re
import socket
from xml.etree import ElementTree as ET

import aiohttp
from zeroconf import Error as ZeroconfError
from zeroconf import IPVersion, ServiceStateChange
from zeroconf.asyncio import AsyncServiceBrowser, AsyncZeroconf

MDNS = {"home_assistant": "_home-assistant._tcp.local.", "shield": "_androidtvremote2._tcp.local."}
SSDP = {
    "tv": "urn:lge-com:service:webos-second-screen:1",
    "denon": "urn:schemas-denon-com:device:AiosDevice:1",
}
RENDERER = "urn:schemas-upnp-org:device:MediaRenderer:1"


def nearby(wifi, host):
    ip = ipaddress.IPv4Address(host)
    return (
        ip in wifi.network
        and ip not in (wifi.network.network_address, wifi.network.broadcast_address)
        and host != wifi.ip
        and not ip.is_loopback
    )


def mdns_choices(wifi, kind, info):
    if not info or not info.port:
        return []
    label = info.name.removesuffix("." + MDNS[kind])
    scheme = "https" if info.port == 443 else "http"
    if kind == "home_assistant":
        props = info.properties
        label = (props.get(b"location_name") or b"").decode(errors="replace") or label
        # TXT values can contain a public URL. Only take a protocol hint.
        # Always build the destination from a local address and service port.
        url = props.get(b"internal_url") or props.get(b"base_url") or b""
        if url.lower().startswith(b"https://"):
            scheme = "https"
    result = []
    for ip in info.parsed_addresses(IPVersion.V4Only):
        if nearby(wifi, ip):
            choice = {"device": kind, "host": ip, "name": label[:80]}
            if kind == "home_assistant":
                choice["origin"] = f"{scheme}://{ip}:{info.port}"
            result.append(choice)
    return result


async def mdns_scan(wifi, kinds):
    types = {MDNS[kind]: kind for kind in kinds}
    names = set()

    def found(zeroconf, service_type, name, state_change):
        del zeroconf  # The browser dispatches named callback arguments.
        if state_change == ServiceStateChange.Removed:
            names.discard((service_type, name))
        else:
            names.add((service_type, name))

    async with AsyncZeroconf(interfaces=[wifi.ip], ip_version=IPVersion.V4Only) as mdns:
        browser = AsyncServiceBrowser(mdns.zeroconf, list(types), handlers=[found])
        try:
            await asyncio.sleep(2)
            entries = sorted(names)
            info = await asyncio.gather(*(mdns.async_get_service_info(t, n, 1500) for t, n in entries))
            return [
                device
                for (t, _), item in zip(entries, info, strict=True)
                for device in mdns_choices(wifi, types[t], item)
            ]
        finally:
            await browser.async_cancel()


async def denon_model(client, host):
    # HEOS speakers advertise AiosDevice too. Only offer a receiver if it
    # reports a model at the same identity endpoint as the Windows driver.
    try:
        async with client.get(f"http://{host}:8080/goform/Deviceinfo.xml", allow_redirects=False) as response:
            if response.status != 200:
                return None
            body = bytearray()
            async for block in response.content.iter_chunked(8192):
                body.extend(block)
                if len(body) > 256 * 1024:
                    return None
        if b"<!DOCTYPE" not in body:
            root = ET.fromstring(body)
            model = (root.findtext("ModelName") or "").strip()
            if root.tag == "Device_Info" and re.fullmatch(r"[a-zA-Z0-9 -]{3,48}", model):
                return model
    except (aiohttp.ClientError, TimeoutError, ET.ParseError, ValueError, LookupError):
        pass
    return None


async def ssdp_scan(wifi, kinds):
    loop = asyncio.get_running_loop()
    found = set()
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
        sock.bind((wifi.ip, 0))
        sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_IF, socket.inet_aton(wifi.ip))
        sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 1)
        sock.setblocking(False)
        for target in [SSDP[k] for k in kinds] + [RENDERER]:
            query = (
                "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\n"
                f'MAN: "ssdp:discover"\r\nMX: 2\r\nST: {target}\r\n\r\n'
            )
            await loop.sock_sendto(sock, query.encode(), ("239.255.255.250", 1900))
        try:
            async with asyncio.timeout(3):
                while True:
                    data, (ip, _) = await loop.sock_recvfrom(sock, 4096)
                    if not nearby(wifi, ip):
                        continue
                    if "tv" in kinds and re.search(rb"lge-com|webos|lg tv|lg smart", data, re.IGNORECASE):
                        found.add(("tv", ip))
                    if "denon" in kinds and b"denon" in data.lower():
                        found.add(("denon", ip))
        except TimeoutError:
            pass

    result = [{"device": k, "host": ip, "name": "LG webOS"} for k, ip in found if k == "tv"]
    receivers = [ip for k, ip in found if k == "denon"]
    if receivers:
        async with aiohttp.ClientSession(timeout=aiohttp.ClientTimeout(total=3)) as client:
            models = await asyncio.gather(*(denon_model(client, ip) for ip in receivers))
            result.extend(
                {"device": "denon", "host": ip, "name": model, "model": model}
                for ip, model in zip(receivers, models, strict=True)
                if model
            )
    return result


async def scan(wifi, device):
    """Return distinct replies and the device types whose search failed."""
    kinds = MDNS.keys() | SSDP.keys() if device == "all" else {device}
    failed = set()

    async def search(lookup, requested):
        try:
            return await lookup(wifi, requested)
        except (OSError, ZeroconfError):
            # A working protocol can still find devices on the same interface.
            failed.update(requested)
            return []

    jobs = [
        search(lookup, kinds & services.keys())
        for services, lookup in ((MDNS, mdns_scan), (SSDP, ssdp_scan))
        if kinds & services.keys()
    ]
    if not jobs:
        raise ValueError("Unknown device type")
    unique = {}
    for rows in await asyncio.gather(*jobs):
        for item in rows:
            unique[item["device"], item.get("origin", item["host"])] = item
    return [unique[key] for key in sorted(unique)], sorted(failed)
