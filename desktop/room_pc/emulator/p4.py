"""One ESP-EMU process per puck. Its only application interface is the emulated UART."""

import asyncio
import base64
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from ..errors import SettingsError
from ..paths import ROOT

IMAGE = ROOT / "hardware/build-live/board-merged.bin"
HOST = ROOT / "desktop/firmware/emulator/live.mjs"
RUNTIME = ROOT / "build/desktop/room_pc/emulator.local.json"


def launch_args():
    options = json.loads(RUNTIME.read_text("utf-8-sig")) if RUNTIME.exists() else {}
    node = shutil.which("node") or options.get("node")
    emu = os.environ.get("ESP_EMU_DIR") or options.get("emulator")
    if not IMAGE.exists() or not node or not emu or not (Path(emu) / "www/pkg/esp_emu_bg.wasm").is_file():
        raise SettingsError("Live P4 image or ESP-EMU missing. Run the live firmware build.")
    return node, HOST, emu, IMAGE


class Puck:
    def __init__(self, remotes=b""):
        self.remotes = remotes
        self.process = None
        self._uart = asyncio.Lock()

    @property
    def running(self):
        return self.process is not None and self.process.returncode is None

    async def close(self):
        async with self._uart:
            await self._stop()

    async def _stop(self):
        if self.running:
            self.process.kill()
            await self.process.wait()
        self.process = None

    async def request(self, data):
        # Pixel reads and JSON frames share a pipe. Keep each reply with its request.
        async with self._uart:
            return await self._exchange(data)

    async def _boot(self):
        # Remotes are separate flash data. Keep only the accepted pair in memory
        # and discard the staging file once ESP-EMU has loaded it.
        with tempfile.TemporaryDirectory() as tmp:
            args = list(launch_args())
            if self.remotes:
                path = Path(tmp) / "remotes.bin"
                path.write_bytes(self.remotes)
                args.append(path)
            self.process = await asyncio.create_subprocess_exec(
                *args,
                stdin=asyncio.subprocess.PIPE,
                stdout=asyncio.subprocess.PIPE,
                stderr=asyncio.subprocess.DEVNULL,
                limit=1024 * 1024,
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
            if not json.loads(await self.process.stdout.readline()).get("ready"):
                raise ValueError("boot")

    async def _exchange(self, data):
        # A fresh boot accepts only a snapshot. Never replay a failed command.
        try:
            async with asyncio.timeout(25 if not self.running else 8):
                if not self.running:
                    if "wheel" not in data or "editor" in data:
                        raise SettingsError("Puck restarted. Refresh the dial and try again.")
                    await self._boot()
                self.process.stdin.write(json.dumps(data, separators=(",", ":")).encode() + b"\n")
                await self.process.stdin.drain()
                line = await self.process.stdout.readline()
                if data.get("panel"):
                    pixels = base64.b64decode(line)
                    if len(pixels) != 466 * 466 * 2:
                        raise ValueError("panel")
                    return pixels
                frame = json.loads(line)
                if "editor" in data:
                    if "editor" not in frame:
                        raise ValueError("editor")
                    return frame["editor"]
                if not frame.get("commands") or "board" not in frame:
                    raise ValueError("frame")
                return frame
        except asyncio.CancelledError:
            await self._stop()
            raise
        except (ValueError, OSError, TimeoutError) as error:
            await self._stop()
            raise SettingsError("Lost contact with the emulated P4. Refresh to reboot it.") from error
