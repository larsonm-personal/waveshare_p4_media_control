"""Optional read-only observation of the paired Shield's current Cast session."""

import asyncio
import json
import subprocess
import time
from contextlib import asynccontextmanager

from ..errors import Problem
from ..paths import ROOT

PYTHON = ROOT / "modules/cast_status/.venv/Scripts/python.exe"
READER = ROOT / "desktop/players/cast_stream.py"
MAX_AGE = 6


@asynccontextmanager
async def connection(host):
    process = await asyncio.create_subprocess_exec(
        PYTHON,
        "-B",
        READER,
        host,
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.DEVNULL,
        creationflags=subprocess.CREATE_NO_WINDOW,
    )

    async def read():
        process.stdin.write(b"read\n")
        await process.stdin.drain()
        async with asyncio.timeout(18):
            line = await process.stdout.readline()
        if not line:
            raise OSError("Cast reader stopped")
        return json.loads(line)

    try:
        yield read
    finally:
        process.stdin.close()
        try:
            await asyncio.wait_for(process.wait(), 1)
        except TimeoutError:
            process.kill()
            await process.wait()


def public_sample(sample):
    # No titles, URLs, session IDs, volume controls or app IDs on the UART.
    result = {key: sample[key] for key in ("active_input", "hdmi_standby") if type(sample.get(key)) is bool}
    # An empty session is a fresh observation even with no HDMI flags.
    result["playback"] = None
    media = sample.get("playback")
    if media and media.get("state") in ("PLAYING", "PAUSED", "BUFFERING"):
        fields = ("state", "position_ms", "duration_ms")
        playback = {key: media[key] for key in fields if media.get(key) is not None}
        if media.get("stream_type") == "LIVE":
            playback["stream_type"] = "LIVE"
        if media.get("codecs"):
            playback["codecs"] = media["codecs"][:96]
        result["playback"] = playback
    return result


class CastWatch:
    """A single explicit watch. Drop its readings on the first observed route change."""

    def __init__(self):
        self.task = self.sample = self.route = self.initial = None
        self.message = ""
        self.expires = 0

    def start(self, host, route):
        if self.task:
            raise Problem("Cast monitoring is already active.")
        if not PYTHON.is_file():
            raise Problem("Set up the optional Cast reader first.")
        initial = route()
        if initial is None:
            raise Problem("Select the paired Shield and wait for its app and receiver input.")
        self.route, self.initial = route, initial
        self.message = "Reading Cast..."
        self.task = asyncio.create_task(self._watch(host))

    def current(self):
        if self.task and self.route() != self.initial:
            self.stop("Cast stopped. The player, connection or input changed.")
        if self.sample and time.monotonic() < self.expires:
            return self.sample
        return None

    def stop(self, message=""):
        task, self.task = self.task, None
        self.sample = self.route = self.initial = None
        self.message = message
        if task and task is not asyncio.current_task():
            task.cancel()
        return task

    async def _watch(self, host):
        task = asyncio.current_task()
        try:
            async with connection(host) as read:
                while self.task is task and self.route() == self.initial:
                    sample = await read()
                    if self.task is not task or self.route() != self.initial:
                        break
                    age = sample.get("read_ms", 0) / 1000
                    if sample.get("unavailable"):
                        self.sample = None
                        attempt, limit = sample["attempt"], sample["limit"]
                        if attempt >= limit:
                            self.stop(f"Cast unavailable after {limit} attempts. Start again to retry.")
                            break
                        self.message = f"Cast unavailable. Retry {attempt}/{limit - 1} next."
                    elif age >= MAX_AGE:
                        self.sample = None
                        self.message = "No fresh Cast reading."
                    else:
                        self.sample = public_sample(sample)
                        self.expires = time.monotonic() + MAX_AGE - age
                        self.message = ""
                    await asyncio.sleep(2)
        except (OSError, TimeoutError, ValueError):
            if self.task is task:
                self.stop("Cast unavailable. Start again to retry.")
        finally:
            if self.task is task:
                self.stop("Cast stopped. The player, connection or input changed.")
