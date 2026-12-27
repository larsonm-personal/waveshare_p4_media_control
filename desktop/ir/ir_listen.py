"""Feed new Athom IR captures to the Windows picker. No transmissions or assignments."""

import argparse
import asyncio
import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from modules.closet_ir import cli as node_cli
from modules.closet_ir.waveform import checked_capture

ROOT = Path(__file__).resolve().parents[2]


def publish(path, presses):
    # Only the eight newest recordings are needed in this temporary mailbox.
    temp = path.with_suffix(".tmp")
    temp.write_text(json.dumps({"version": 1, "commands": presses}), encoding="utf-8")
    temp.replace(path)


async def collect(node, boot, last, presses):
    """Read one page of new IDs. Never reuse history across an ESPHome restart."""
    page = await node.call("since", after_id=last)
    if page.get("boot") != boot or "error" in page:
        raise RuntimeError("IR history changed. Restart the listener.")
    for item in page["items"]:
        last = item["id"]
        frame = await node.frame(last)
        try:
            # The receiver measures timing only. Drop the library's carrier default.
            signal = checked_capture(frame, boot, last, 38000)
        except ValueError:
            continue  # Expired captures, noise or incomplete frames.
        presses[f"Press {last}"] = {"timings_us": signal["timings_us"]}
        if len(presses) > 8:
            del presses[next(iter(presses))]
    return last


async def listen(args):
    exe = ROOT / "puck.exe"
    if not exe.is_file():
        exe = ROOT / "build" / "Release" / "puck.exe"
    if not exe.is_file() or not args.database.exists():
        raise RuntimeError("Build the Windows dial and prepare the IR folder or index first.")
    node = node_cli.connection(args.host, args.expected_name)
    with TemporaryDirectory() as folder:
        path = Path(folder) / "recent.local.json"
        presses = {}
        publish(path, presses)
        async with node:
            async with asyncio.timeout(10):
                initial = await node.call("history", limit=1)
            if "error" in initial:
                raise RuntimeError("Cannot read IR history.")
            last = initial["last_id"]
            window = await asyncio.create_subprocess_exec(
                str(exe), "--ir-picker", str(args.database), str(path)
            )
            print("Ready. Press a handset key, tap Refresh presses and choose the new ID.")
            try:
                while window.returncode is None:
                    await asyncio.sleep(0.75)
                    if window.returncode is not None:
                        break
                    async with asyncio.timeout(10):
                        new = await collect(node, initial["boot"], last, presses)
                    if new != last:
                        publish(path, presses)
                        last = new
            finally:
                if window.returncode is None:
                    window.terminate()
                await window.wait()


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("database", type=Path, help="Local .ir directory or Beamhound index")
    cli.add_argument("--host", help="Address of the closet receiver")
    cli.add_argument("--expected-name", default=node_cli.DEFAULT_NODE)
    args = cli.parse_args()
    try:
        from aioesphomeapi import APIConnectionError
    except ModuleNotFoundError:
        cli.error("Use the Python environment from modules/closet_ir.")
    try:
        asyncio.run(listen(args))
    except KeyboardInterrupt:
        return 130
    except (APIConnectionError, TimeoutError, OSError, RuntimeError, ValueError) as error:
        print(f"IR listener stopped. {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
