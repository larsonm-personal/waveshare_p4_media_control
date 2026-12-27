"""Independent read-only samples and a bounded watch on the configured Wi-Fi."""

import asyncio
import math
import time
from dataclasses import dataclass, field

from . import heos

FRESH_SECONDS = 30
WATCH_SECONDS = 10 * 60
ATTEMPTS = 3


@dataclass
class Sample:
    value: dict
    checked: int = field(default_factory=lambda: int(time.time()))
    received: float = field(default_factory=time.monotonic)

    def current(self, now):
        if "error" not in self.value and now - self.received >= FRESH_SECONDS:
            return {"stale": True}
        return self.value


class RoomWatch:
    """The server calls poll only after checking the Wi-Fi for this pass."""

    def __init__(self, equipment):
        self.equipment = equipment
        self.wifi = None
        self.deadline = self.next_poll = 0
        self.tasks = {}
        self.message = ""
        self.recording = None

    def start(self, wifi, *, continuous=False):
        if self.wifi:
            return False
        self.wifi = wifi
        self.deadline = None if continuous else time.monotonic() + WATCH_SECONDS
        self.message = ""
        self.poll()
        return True

    def finish_recording(self, *, discard=False):
        if self.recording:
            self.recording.finished = True
        if reader := self.tasks.get("heos"):
            reader.cancel()
        if discard:
            self.recording = None

    def poll(self):
        self.next_poll = time.monotonic() + 3
        for name in self.equipment.locks:
            self._poll_device(name)

    def _poll_device(self, name):
        if not self.equipment.profile.data.get(name):
            return
        task = self.tasks.get(name)
        if task and not task.done():
            return  # Never queue another read behind a slow device.
        if name in self.equipment.blocked:
            return
        sample = self.equipment.last.get(name)
        failures = sample.value.get("attempt", 0) if task and sample else 0
        capture = self.recording if name == "denon" else None
        if failures >= ATTEMPTS:
            if capture:
                self.finish_recording()  # The rest of the room may still be polling.
            return
        self.tasks[name] = asyncio.create_task(self._refresh(name, failures + 1, capture))

    async def _refresh(self, name, attempt, capture):
        started = time.monotonic()
        sample = await self.equipment.refresh(name, self.wifi, attempt=attempt)
        # A skipped poll or a result from before Start must never become a new reading.
        if sample is not None and capture and capture is self.recording:
            capture.observe(started, sample)
            if capture.finished:
                self.finish_recording()
            elif capture.heos_host and len(capture.samples) == 1:
                self.tasks["heos"] = asyncio.create_task(heos.record(capture))

    async def check(self, wifi):
        if not self.wifi:
            return
        if wifi != self.wifi:
            await self.stop("Updates stopped. Reconnect to your home Wi-Fi, then choose Resume updates.")
            self.equipment.last.clear()
        elif self.deadline is not None and time.monotonic() >= self.deadline:
            await self.stop("Watch finished after 10 minutes.")
        elif time.monotonic() >= self.next_poll:
            self.poll()
            if all(task.done() for task in self.tasks.values()):
                await self.stop("No devices responded. Check their connections, then choose Refresh.")

    async def cancel_poll(self, name):
        task = self.tasks.get(name)
        if task and not task.done():
            task.cancel()
            await asyncio.gather(task, return_exceptions=True)

    async def reconnect(self, name):
        """Replace just the approved device's stream, keeping other subscriptions live."""
        await self.cancel_poll(name)
        if self.wifi:
            self._poll_device(name)

    async def stop(self, message=""):
        if self.recording:
            self.recording.finished = True
        tasks = self.tasks
        self.wifi, self.tasks, self.message = None, {}, message
        for task in tasks.values():
            task.cancel()
        if reader := self.equipment.cast.stop():
            tasks["cast"] = reader
        await asyncio.gather(*tasks.values(), return_exceptions=True)

    def status(self):
        seconds = max(0, math.ceil(self.deadline - time.monotonic())) if self.wifi and self.deadline else 0
        return {"active": bool(self.wifi), "seconds": seconds, "message": self.message}
