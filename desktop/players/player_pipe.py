"""Common launcher and private, line-delimited playback feed for the Windows viewer."""

import argparse
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def options(description, *, titles=False, player_id=False):
    cli = argparse.ArgumentParser(description=description)
    source = cli.add_mutually_exclusive_group(required=True)
    source.add_argument("--demo", action="store_true", help="Cycle offline samples")
    source.add_argument("--host", help="One known player")
    if titles:
        cli.add_argument("--title", action="store_true", help="Include the reported media title")
    if player_id:
        cli.add_argument("--player-id", type=int, help="Choose one player reported by the host")
    view = cli.add_mutually_exclusive_group()
    view.add_argument("--denon-input", help="Combine with the Denon viewer on this exact main-zone input")
    view.add_argument(
        "--display", type=Path, help="Use display switches from this JSON file in the player-only view"
    )
    args = cli.parse_args()
    if player_id and args.demo and args.player_id is not None:
        cli.error("--player-id requires --host")
    if args.denon_input is not None and (args.demo or not args.denon_input.strip()):
        cli.error("--denon-input requires --host and the input label reported by the Denon")
    return args


def send(window, sample):
    # A private pipe keeps the latest reading out of files and off the network.
    window.stdin.write((json.dumps(sample, allow_nan=False) + "\n").encode())


def watch(window, samples, seconds=2):
    for sample in samples:
        send(window, sample)
        try:
            window.wait(timeout=seconds)
            return
        except subprocess.TimeoutExpired:
            pass


def executable():
    exe = ROOT / "puck.exe"
    if not exe.is_file():
        exe = ROOT / "build" / "Release" / "puck.exe"
    if not exe.is_file():
        raise SystemExit("Build puck.exe first or run from the unpacked Windows folder.")
    return exe


def display(flags, samples, seconds=2, *, settings=None):
    if settings:
        flags = [*flags, "--display", settings]
    with subprocess.Popen([executable(), *flags], stdin=subprocess.PIPE, bufsize=0) as window:
        try:
            watch(window, samples, seconds)
        except BrokenPipeError:
            pass  # The user closed the dial during a read.
        except KeyboardInterrupt:
            window.terminate()
