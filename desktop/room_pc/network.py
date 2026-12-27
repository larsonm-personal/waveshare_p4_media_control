"""Windows Wi-Fi and the password-protected LAN listener."""

import asyncio
import hashlib
import hmac
import ipaddress
import json
import math
import os
import secrets
import ssl
import subprocess
import time
from dataclasses import dataclass, field
from pathlib import Path

from aiohttp import web

from desktop.firmware import webmin

from .errors import Problem
from .paths import HERE
from .storage.credentials import seal, unseal
from .storage.profile import save

LOCAL = "127.0.0.1:18442"
PORT = 18443
SESSION_IDLE = 15 * 60
WIFI_MAX_AGE = 30  # Reject requests after a long sleep until the next successful check.
POWERSHELL = Path(os.environ["SYSTEMROOT"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
OPENSSL = Path(os.environ["PROGRAMFILES"]) / "Git/mingw64/bin/openssl.exe"


@dataclass(frozen=True)
class Wifi:
    ssid: str
    ip: str
    prefix: int
    index: int
    category: str
    # Reception can change between probes while the same Wi-Fi lease stays valid.
    bars: int | None = field(default=None, compare=False)

    @property
    def network(self):
        return ipaddress.ip_network((self.ip, self.prefix), strict=False)

    def accepts(self, remote):
        return ipaddress.ip_address(remote) in self.network


async def powershell(script, *args, process_timeout=20):
    def run():
        return subprocess.run(
            [POWERSHELL, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", HERE / script, *args],
            timeout=process_timeout,
            check=True,
            creationflags=subprocess.CREATE_NO_WINDOW,
            stdin=subprocess.DEVNULL,
            capture_output=True,
        ).stdout

    return await asyncio.to_thread(run)


def parse_wifi(raw):
    current = Wifi(**json.loads(raw))
    if current.ssid and current.network.is_private and 8 <= current.prefix <= 30:
        return current
    raise ValueError("Expected a private Wi-Fi subnet.")


async def wifi_now():
    try:
        return parse_wifi(await powershell("wifi.ps1"))
    except (ValueError, TypeError, OSError, subprocess.SubprocessError):
        raise Problem("Connect to the configured Wi-Fi network to use the equipment.") from None


class WifiProbe:
    """Reuse one unelevated PowerShell process for the periodic network checks."""

    def __init__(self):
        self.process = None

    async def read(self):
        try:
            async with asyncio.timeout(20):
                if self.process is None:
                    self.process = await asyncio.create_subprocess_exec(
                        POWERSHELL,
                        "-NoProfile",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-File",
                        HERE / "wifi.ps1",
                        "-Watch",
                        stdin=subprocess.PIPE,
                        stdout=subprocess.PIPE,
                        stderr=subprocess.DEVNULL,
                        creationflags=subprocess.CREATE_NO_WINDOW,
                    )
                self.process.stdin.write(b"check\n")
                await self.process.stdin.drain()
                return parse_wifi(await self.process.stdout.readline())
        except (OSError, TimeoutError, TypeError, ValueError):
            return None

    async def close(self):
        if self.process is None:
            return
        process, self.process = self.process, None
        process.stdin.close()
        try:
            await asyncio.wait_for(process.wait(), 2)
        except TimeoutError:
            process.kill()
            await process.wait()


def tls(directory, ip):
    """Persist a self-signed leaf and an encrypted private key, scoped to this address."""
    cert, key = directory / "webmin.crt", directory / "webmin.pem"
    info = directory / "certificate.local.json"
    record = json.loads(info.read_bytes()) if info.exists() else {}
    if (
        record.get("ip") != ip
        or not cert.exists()
        or not key.exists()
        or record.get("refresh", 0) <= time.time()
    ):
        password = secrets.token_urlsafe(32)
        subprocess.run(
            [
                OPENSSL,
                "req",
                "-newkey",
                "rsa:2048",
                "-x509",
                "-sha256",
                "-days",
                "365",
                "-subj",
                "/CN=Media-Puck",
                "-addext",
                "subjectAltName=IP:" + ip,
                "-addext",
                "basicConstraints=critical,CA:FALSE",
                "-keyout",
                key,
                "-out",
                cert,
                "-passout",
                "stdin",
            ],
            input=(password + "\n").encode(),
            creationflags=subprocess.CREATE_NO_WINDOW,
            timeout=30,
            check=True,
            capture_output=True,
        )
        save(
            info,
            json.dumps(
                {"ip": ip, "refresh": time.time() + 360 * 86400, "key": seal(password, "tls/" + ip)}
            ).encode(),
        )
    else:
        password = unseal(record["key"], "tls/" + ip)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key, password)
    der = ssl.PEM_cert_to_DER_cert(cert.read_text("ascii"))
    return context, hashlib.sha256(der).digest().hex(":").upper()


class Lan:
    def __init__(self, profile, on_revoke=None):
        self.profile = profile
        self.site = self.wifi = None
        self.fingerprint = ""
        self.checked_at = self.next_try = 0
        self.busy = False
        self._pairing_owner = None
        self.on_revoke = on_revoke
        self.delay = 1
        self.sessions = {}
        self.login_lock = asyncio.Lock()

    @property
    def pairing_owner(self):
        return self._pairing_owner

    @pairing_owner.setter
    def pairing_owner(self, owner):
        previous = self._pairing_owner
        self._pairing_owner = owner
        if previous and previous != owner and self.on_revoke:
            self.on_revoke(previous)

    @property
    def active(self):
        return self.site is not None and time.monotonic() - self.checked_at < WIFI_MAX_AGE

    def status(self):
        if not self.active:
            return {"active": False}
        return {
            "active": True,
            "url": f"https://{self.wifi.ip}:{PORT}",
            "subnet": str(self.wifi.network),
            "sha256": self.fingerprint,
        }

    def dial_status(self, wifi):
        """Only the information shown on the authenticated dial. No credentials."""
        if wifi is None:
            return {"hint": "Connect to Wi-Fi first"}
        info = {"ssid": wifi.ssid, "ip": wifi.ip}
        if wifi.bars is not None:
            info["bars"] = wifi.bars
        if self.active and wifi == self.wifi:
            info["webmin"] = self.status()["url"]
        elif self.profile.data.get("wifi", wifi.ssid) != wifi.ssid:
            info["hint"] = "Reconnect to your saved Wi-Fi"
        else:
            info["hint"] = "Choose Share on LAN to enable it"
        return info

    async def set_password(self, wifi, password):
        if not 10 <= len(password) <= 128 or len(password.encode()) > 128:
            raise Problem("Use 10 or more characters and at most 128 UTF-8 bytes.")
        async with self.login_lock:
            await asyncio.to_thread(webmin.save, self.profile.admin, wifi.ssid, password.encode())
            self.verifier = webmin.validate(json.loads(self.profile.admin.read_bytes()))
            self.sessions.clear()
            self.pairing_owner = None

    def inherit_listener(self, previous):
        # Keep the existing socket, password lockout and signed-in sessions.
        # Setup approval and pending pairing attempts end on a code restart.
        self.next_try, self.delay = previous.next_try, previous.delay
        if previous.site:
            self.site, previous.site = previous.site, None
            self.wifi = Wifi(**vars(previous.wifi))
            self.checked_at = previous.checked_at
            self.verifier = previous.verifier
            self.fingerprint = previous.fingerprint
            self.sessions = previous.sessions

    async def start(self, runner, wifi, password, *, before_bind=None):
        if self.busy or self.site:
            raise Problem("LAN sharing is already starting or running.")
        self.busy = True
        try:
            if password:
                await self.set_password(wifi, password)
            if not self.profile.admin.exists():
                raise Problem("Choose a Webmin password first.")
            doc = json.loads(self.profile.admin.read_bytes())
            self.verifier = webmin.validate(doc)
            if wifi.ssid != doc["wifi_ssid"]:
                raise Problem("Return to the configured Wi-Fi to share Webmin.")
            context, self.fingerprint = await asyncio.to_thread(tls, self.profile.directory, wifi.ip)
            try:
                await powershell(
                    "webmin-firewall.ps1",
                    "-Request",
                    "-ServerId",
                    str(os.getpid()),
                    "-Address",
                    wifi.ip,
                    "-Prefix",
                    str(wifi.prefix),
                    # Allow Windows to finish the interactive prompt before timing out the helper.
                    process_timeout=180,
                )
            except subprocess.SubprocessError:
                raise Problem("Firewall approval timed out, was cancelled or could not start.") from None
            if await wifi_now() != wifi:
                raise Problem("Wi-Fi changed. Start sharing again.")
            if before_bind:
                await before_bind()
            site = web.TCPSite(runner, wifi.ip, PORT, ssl_context=context)
            await site.start()
            self.wifi, self.site = wifi, site
            self.checked_at = time.monotonic()
        finally:
            self.busy = False

    async def check(self, current):
        if self.site is None:
            return
        if current != self.wifi:
            await self.stop()
            return
        self.checked_at = time.monotonic()
        self.sessions = {key: expires for key, expires in self.sessions.items() if expires > self.checked_at}
        if self.pairing_owner not in self.sessions:
            self.pairing_owner = None

    def authorized(self, cookie):
        now = time.monotonic()
        if self.sessions.get(cookie, 0) <= now:
            return False
        self.sessions[cookie] = now + SESSION_IDLE
        return True

    async def login(self, password, *, pairing_for=None):
        site = self.site
        async with self.login_lock:
            remaining = self.next_try - time.monotonic()
            if remaining > 0:
                raise Problem(f"Wait {math.ceil(remaining)} seconds before trying again.")
            self.next_try = time.monotonic() + self.delay
            actual = await asyncio.to_thread(webmin.encode, password.encode(), self.verifier.split("$")[2])
            if site is not self.site or not self.active or not hmac.compare_digest(self.verifier, actual):
                self.delay = min(self.delay * 2, 10)
                raise Problem("Sign-in failed. Check the Webmin password.")
            self.delay = 1
            if pairing_for is not None:
                if not self.authorized(pairing_for):
                    raise Problem("Sign in to Webmin again.")
                self.pairing_owner = pairing_for
                return None
            session = secrets.token_urlsafe(32)
            self.sessions[session] = time.monotonic() + SESSION_IDLE
            return session

    async def stop(self):
        self.pairing_owner = None
        self.sessions.clear()
        if self.site:
            site, self.site = self.site, None
            await site.stop()
