"""Keep the Wi-Fi listener alive while replacing the room and its emulated P4."""

import asyncio
import importlib
import sys
import time

from aiohttp import web

from . import source_watch as watch
from .app import Room


def application(profile, listener, reload_python):
    # Import a fresh copy of our packages. Old handlers keep their module
    # globals until all of their tasks have stopped. Do not reload libraries.
    previous = {}
    if reload_python:
        importlib.invalidate_caches()
        previous = {
            name: sys.modules.pop(name)
            for name in list(sys.modules)
            if name.partition(".")[0] in ("desktop", "modules")
        }
    try:
        room_type = importlib.import_module("desktop.room_pc.app").Room
        settings = importlib.import_module("desktop.room_pc.storage.profile").Profile
        return room_type(settings(profile.directory, profile.usb), listener=listener)
    except Exception:
        if previous:
            for name in list(sys.modules):
                if name.partition(".")[0] in ("desktop", "modules"):
                    del sys.modules[name]
            sys.modules.update(previous)
        raise


class LiveHost:
    """One long-lived HTTP server. Each room owns its own routes and equipment."""

    def __init__(self, profile):
        self.requests = 0
        self.ready = asyncio.Event()
        self.ready.set()
        server = web.Server(self.handle, request_factory=self.request, access_log=None)
        self.listener = web.ServerRunner(server, shutdown_timeout=2)
        self.room = Room(profile, load=False, listener=self.listener)

    def request(self, *args, **kwargs):
        return self.room.runner.server.request_factory(*args, **kwargs)

    async def handle(self, request):
        await self.ready.wait()
        self.requests += 1
        try:
            return await self.room.runner.server.request_handler(request)
        finally:
            self.requests -= 1

    async def setup(self):
        await self.room.runner.setup()
        await self.listener.setup()

    async def close(self):
        await self.room.lan.stop()
        await self.listener.cleanup()
        await self.room.runner.cleanup()

    def busy(self):
        room = self.room
        return (
            self.requests
            or room.lan.busy
            or room.pairings.pending
            or room.monitor.recording
            or (room.dial and (room.dial.lock.locked() or room.dial.pending_scene or room.dial.check_at))
            or any(t and not t.done() for t in (room.scene_write, room.lighting_task))
        )

    async def restart(self, reload_python):
        old = self.room
        self.ready.clear()
        try:
            candidate = application(old.profile, self.listener, reload_python)
            await candidate.runner.setup()
            try:
                if not candidate.dial or candidate.profile.data.get("wifi") != old.profile.data.get("wifi"):
                    raise ValueError("Check the room settings or Wi-Fi")
                # Boot before retiring the current emulator. A broken build
                # should never take the working controls down with it.
                await candidate.dial.frame({})
            except BaseException:
                await candidate.runner.cleanup()
                raise
            active = old.monitor.wifi is not None
            old.stop.set()
            await self.monitor
            await old.runner.cleanup()
            candidate.devices.blocked.update(old.devices.blocked)
            candidate.portal.local_session = old.portal.local_session
            candidate.portal.ticket = old.portal.ticket
            candidate.portal.last_seen = old.portal.last_seen
            candidate.lan.inherit_listener(old.lan)
            self.room = candidate
            self.monitor = asyncio.create_task(candidate.watch())
            if active:
                await candidate.start_live()
        finally:
            self.ready.set()

    async def run(self, interval=1.5):
        changes = watch.Changes(await asyncio.to_thread(watch.sources))
        self.monitor = asyncio.create_task(self.room.watch())
        try:
            while not self.monitor.done():
                await asyncio.wait([self.monitor], timeout=interval)
                if self.monitor.done():
                    break
                snapshot = await asyncio.to_thread(watch.sources)
                changed = changes.ready(snapshot)
                if snapshot == changes.accepted:
                    changes.failed = None
                    self.room.code_update = ""
                if not changed or self.busy():
                    continue
                try:
                    work = watch.targets(changed)
                    if work == {"web"}:
                        self.room.portal.refresh_assets()
                    else:
                        self.room.code_update = "Updating Media Puck..."
                        await asyncio.to_thread(watch.build, work)
                        while self.busy() and not self.monitor.done():
                            await asyncio.wait([self.monitor], timeout=0.5)
                        if self.monitor.done():
                            break
                        current = await asyncio.to_thread(watch.sources)
                        if "p4" in work:
                            # Ignore our own output. Another edit means build again before switching.
                            snapshot[watch.IMAGE] = current[watch.IMAGE]
                        if snapshot != current:
                            continue
                        await self.restart(any(name.endswith(".py") for name in changed))
                    self.room.code_update = ""
                    changes.accept(snapshot)
                except Exception as error:
                    self.room.code_update = (
                        "Code reload failed. Keeping the current version. "
                        "Check build/desktop/room_pc/reload.log."
                    )
                    changes.failed = snapshot
                    watch.LOG.parent.mkdir(exist_ok=True, parents=True)
                    with watch.LOG.open("a", encoding="utf-8") as log:
                        print(time.ctime(), type(error).__name__, *sorted(changed)[:10], file=log)
            await self.monitor
        finally:
            self.room.stop.set()
            await asyncio.gather(self.monitor, return_exceptions=True)
