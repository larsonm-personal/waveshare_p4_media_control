"""Compare HEOS changes with a Denon recording. No player or source controls."""

import asyncio
import json
import subprocess
import time

from ..paths import ROOT

MODULE = ROOT / "modules/heos"
PYTHON = MODULE / ".venv/Scripts/python.exe"
READER = MODULE / "heos_status.py"


async def record(capture):
    """Subscribe once, only for the active portion of this recording."""
    process = None
    try:
        async with asyncio.timeout(capture.deadline - time.monotonic()):
            process = await asyncio.create_subprocess_exec(
                PYTHON,
                "-B",
                READER,
                capture.heos_host,
                "--host-player",
                "--watch",
                stdout=asyncio.subprocess.PIPE,
                stderr=asyncio.subprocess.DEVNULL,
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
            async for line in process.stdout:
                if not capture.heos_change(json.loads(line)):
                    return
            status = await process.wait()
            capture.heos_change({"state": "NO_MATCH" if status == 2 else "UNAVAILABLE"})
    except (OSError, ValueError):
        capture.heos_change({"state": "UNAVAILABLE"})
    finally:
        if process and process.returncode is None:
            process.kill()
            await process.wait()
