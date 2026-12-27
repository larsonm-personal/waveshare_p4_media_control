"""Render a short receiver recording through a separate, offline P4."""

import argparse
import asyncio
import base64
import json
import subprocess
import zlib
from pathlib import Path

from ..equipment.recording import heos_fields
from ..errors import SettingsError
from ..paths import READER, ROOT
from ..storage.usb_files import convert
from .p4 import Puck

SHARED = ROOT / "desktop/firmware/shared"
VIEW = Path(__file__).with_name("review")


def observations(path):
    return decode(path.read_bytes())


def decode(recording):
    """Use the native replay clock and monitor, including expiry and source changes."""
    process = subprocess.run(
        [READER, "--replay"],
        input=recording,
        stdout=subprocess.PIPE,
        creationflags=subprocess.CREATE_NO_WINDOW,
        check=False,
    )
    if process.returncode or not process.stdout:
        raise SettingsError("Choose a nonempty Denon recording and rebuild puck_receiver if needed.")
    events = [json.loads(line) for line in process.stdout.splitlines()]
    # The independent HEOS timeline is for human comparison only. The P4
    # still receives just the receiver sample validated by the native reader.
    try:
        for event, raw in zip(events, recording.splitlines(), strict=True):
            row = json.loads(raw)
            if "heos" in row:
                event["heos"] = [{"at_ms": int(item["at_ms"]), **heos_fields(item)} for item in row["heos"]]
    except (ValueError, TypeError, KeyError, OverflowError) as error:
        raise SettingsError("Invalid HEOS comparison in this recording.") from error
    return events


async def render(events):
    # Start with the embedded defaults. Never open the live profile or USB directory.
    board = Puck()
    wheel = convert({}, {})["wheel"]
    panels = []
    try:
        for event in events:
            request = {"readings": {"denon": event["denon"]}}
            if not panels:
                request["wheel"] = wheel
            await board.request(request)
            pixels = await board.request({"panel": True})
            panels.append(base64.b64encode(zlib.compress(pixels)).decode("ascii"))
    finally:
        await board.close()
    return panels


def page(events, panels):
    template = (VIEW / "index.html").read_text("ascii")
    styles = (SHARED / "shell.css").read_text("ascii") + (VIEW / "review.css").read_text("ascii")
    scripts = (SHARED / "panel_pixels.js").read_text("ascii") + (VIEW / "review.js").read_text("ascii")
    # A receiver-supplied name must never close the data block.
    data = json.dumps({"events": events, "panels": panels}, separators=(",", ":")).replace("<", "\\u003c")
    return (
        template.replace("/* styles */", styles)
        .replace("/* scripts */", scripts)
        .replace("<!-- recording -->", data)
    )


async def offline_review(recording):
    """Render a Webmin export without storing a copy in the room profile."""
    events = await asyncio.to_thread(decode, recording.encode("utf-8"))
    return page(events, await render(events))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("recording", type=Path)
    parser.add_argument("output", type=Path, help="A new offline HTML file")
    args = parser.parse_args()
    if args.output.suffix.lower() != ".html" or args.output.exists():
        parser.error("Choose a new .html file.")
    try:
        events = observations(args.recording)
        panels = asyncio.run(render(events))
        report = page(events, panels)
        with args.output.open("x", encoding="ascii") as output:
            output.write(report)
    except (OSError, SettingsError) as error:
        parser.error(str(error))
    print(f"Wrote {len(events)} P4 readings to {args.output}")


if __name__ == "__main__":
    main()
