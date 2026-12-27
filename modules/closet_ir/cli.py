"""Query the closet AR01V3 directly and manage named infrared commands."""

import argparse
import asyncio
import getpass
import json
import os
from pathlib import Path

from . import ir_library, waveform
from .ir import Node

DEFAULT_NODE = "iotorero-ir-rf"


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--library", type=Path, default=ir_library.DEFAULT_PATH, help="Local command file")
    parser.add_argument(
        "--expected-name", default=DEFAULT_NODE, help="Required ESPHome node identity (default: %(default)s)"
    )
    parser.add_argument("--host", help="IP address or hostname (default: <expected-name>.local)")
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("latest")
    commands.add_parser("history").add_argument("--limit", type=int, default=8, choices=range(1, 9))
    commands.add_parser("since").add_argument("after_id", type=int)
    commands.add_parser("get").add_argument("capture_id", type=int)
    commands.add_parser("clear", help="Erase RAM history for this boot").add_argument("boot_id", type=int)
    replay = commands.add_parser("replay", allow_abbrev=False, help="Preview a capture from device RAM")
    save = commands.add_parser("save", help="Save a specific capture under a local name")
    save.add_argument("name")
    for cmd in (replay, save):
        cmd.add_argument("boot_id", type=int)
        cmd.add_argument("capture_id", type=int)
        cmd.add_argument("--carrier-hz", type=int, default=38000)
    commands.add_parser("list", help="List saved buttons offline")
    send = commands.add_parser("send", allow_abbrev=False, help="Preview a saved button offline")
    send.add_argument("name")
    for cmd in (send, replay):
        cmd.add_argument("--transmit", action="store_true", help="Physically send one frame")
    return vars(parser.parse_args(argv))


def connection(host, expected_name):
    key = os.environ.get("ESPHOME_IR_KEY") or getpass.getpass("ESPHome API encryption key: ")
    return Node(expected_name, key.strip(), host=host)


async def send_once(signal, host, expected_name):
    """Send this checked snapshot without reloading its local name."""
    proxy = connection(host, expected_name)
    async with asyncio.timeout(15), proxy as node:
        node.transmit(signal)


async def run(argv=None):
    args = parse_args(argv)
    path = args.pop("library")
    action = args.pop("action")
    if action == "list":
        return sorted(ir_library.load(path))
    if action == "send":
        entry = ir_library.entry(args["name"], path)
        signal = waveform.checked_signal(entry)
        preview = waveform.preview(signal, name=args["name"])
        if "origin" in entry:
            preview["origin"] = entry["origin"]
        if not args["transmit"]:
            return {**preview, "status": "preview only"}

        await send_once(signal, args["host"], args["expected_name"])
        return {**preview, "status": "submitted, appliance state unconfirmed"}

    proxy = connection(args.pop("host"), args.pop("expected_name"))
    async with asyncio.timeout(15), proxy as node:
        if action in ("save", "replay"):
            frame = await node.frame(args["capture_id"])
            if action == "save":
                ir_library.save(frame=frame, path=path, **args)
                return {"saved": args["name"], "library": str(path)}
            transmit = args.pop("transmit")
            signal = waveform.checked_capture(frame, **args)
            if not transmit:
                return waveform.preview(
                    signal, boot_id=args["boot_id"], capture_id=args["capture_id"], status="preview only"
                )
            node.require_transmitter()
            # The node checks boot and capture ID again at the instant of replay.
            return await node.call("replay", **args)
        if action in ("latest", "get"):
            return await node.frame(**args)
        return await node.call(action, **args)


if __name__ == "__main__":
    try:
        result = asyncio.run(run())
    except TimeoutError:
        raise SystemExit("ESPHome timeout. Verify the appliance before retrying.") from None
    except (OSError, ValueError, RuntimeError) as error:
        raise SystemExit(str(error)) from None
    print(json.dumps(result, indent=2))
    if isinstance(result, dict) and "error" in result:
        raise SystemExit(1)
