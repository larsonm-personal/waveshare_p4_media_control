"""Windows shortcut entry point. Run directly from any working directory."""

import asyncio
import ctypes
import os
import sys
from pathlib import Path

import aiohttp
from aiohttp import web

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from desktop.room_pc.errors import Problem
from desktop.room_pc.live_host import LiveHost
from desktop.room_pc.network import PORT
from desktop.room_pc.paths import ROOT
from desktop.room_pc.portal import LOCAL_URL, revision
from desktop.room_pc.storage.credentials import seal, unseal
from desktop.room_pc.storage.profile import Profile, save


async def bind_local(host):
    await web.TCPSite(host.listener, "127.0.0.1", 18442).start()


async def existing(host, ticket, page, replace):
    """Open the existing room, or explicitly replace an older launcher."""
    headers = {"X-Puck": "1", "Origin": LOCAL_URL}
    async with aiohttp.ClientSession(
        LOCAL_URL,
        headers=headers,
        cookie_jar=aiohttp.CookieJar(unsafe=True),
        timeout=aiohttp.ClientTimeout(total=12),
        raise_for_status=True,
    ) as client:
        # Verify the listener before giving it the locally protected ticket.
        async with client.get("/api/ready", allow_redirects=False) as response:
            if (await response.json())["id"] != revision(ticket.encode()):
                raise RuntimeError("Local port in use.")
        if not replace:
            os.startfile(page + ticket)
            return False
        async with client.post("/api/login", json={"ticket": ticket}, allow_redirects=False) as response:
            await response.json()

        async def sharing():
            async with client.get("/api/state", allow_redirects=False) as response:
                return (await response.json())["share"]

        previous = await sharing()

        async def handoff():
            # Do not interrupt the previous process if elevation was cancelled
            # or someone stopped sharing during the Windows prompt.
            if await sharing() != previous:
                raise RuntimeError("Sharing changed.")
            try:
                async with client.post("/api/quit", json={}, allow_redirects=False) as response:
                    if response.status != 200:
                        raise RuntimeError("Could not close the previous room.")
            except aiohttp.ServerDisconnectedError:
                pass  # The old listener can close before the final reply arrives.
            async with asyncio.timeout(15):
                while True:
                    try:
                        await bind_local(host)
                        return
                    except OSError:
                        await asyncio.sleep(0.25)

        if previous["active"]:
            wifi = await host.room.wifi()
            if previous["url"] != f"https://{wifi.ip}:{PORT}":
                raise RuntimeError("Wi-Fi changed.")
            await host.room.lan.start(host.listener, wifi, "", before_bind=handoff)
        else:
            await handoff()
        return True


async def launch(share=False, replace=False):
    page = LOCAL_URL + ("/?share#" if share else "/#")
    profile = Profile(Path(os.environ["LOCALAPPDATA"]) / "MediaPuck", ROOT / "pc_usb")
    host = LiveHost(profile)
    room = host.room
    ticket_file = profile.directory / "launcher.local"
    await host.setup()
    try:
        try:
            await bind_local(host)
        except OSError:
            ticket = unseal(ticket_file.read_text("ascii"), "launch")
            if not await existing(host, ticket, page, replace):
                return
        # Only the process owning the room can consume the one-use USB forms.
        room.load_settings()
        save(ticket_file, seal(room.portal.ticket, "launch").encode())
        os.startfile(page + room.portal.ticket)
        await room.start_live()
        await host.run()
    finally:
        await host.close()


if __name__ == "__main__":
    try:
        asyncio.run(launch(share="--share" in sys.argv[1:], replace="--replace" in sys.argv[1:]))
    except Exception as error:
        message = "Check port 18442 and the MediaPuck folder in Local AppData."
        if isinstance(error, Problem):
            message = str(error)
        ctypes.windll.user32.MessageBoxW(
            None,
            message,
            "Media Puck could not start",
            16,
        )
