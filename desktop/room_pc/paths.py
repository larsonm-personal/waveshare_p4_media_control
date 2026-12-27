"""Paths shared by the emulator, equipment and LAN host."""

from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SIM = ROOT / "build/Media-puck-updates.html"
READER = ROOT / "build/Release/puck_receiver.exe"
