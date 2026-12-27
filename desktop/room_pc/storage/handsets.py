"""Prepare an optional remote partition alongside the room's editable files."""

import hashlib
import json
import stat
import subprocess
from pathlib import Path

from desktop.remotes.catalog import PROFILES, illustrated
from desktop.remotes.pack import drawings, pack

from ..errors import SettingsError
from ..paths import ROOT
from .usb_files import publish

CHECKER = ROOT / "build/Release/puck_remote_check.exe"
DEFAULTS = ROOT / "src/defaults/room.json"


def publish_profiles(folder: Path) -> None:
    """Repair the stock templates. Preserve edited layouts and private additions."""
    for profile in PROFILES.glob("*/profile.jsonc"):
        target = folder / profile.parent.name
        target.mkdir(parents=True, exist_ok=True)
        for file in (profile, profile.with_name("face.svg")):
            content = file.read_bytes()
            publish(target / (file.stem + ".template" + file.suffix), content, locked=True)
            live = target / file.name
            if not live.exists():
                publish(live, content)
            elif not live.stat().st_mode & stat.S_IWRITE:
                live.chmod(stat.S_IREAD | stat.S_IWRITE)


def menu(folder: Path, selections: dict) -> dict:
    """The unlock-protected editor loads pictures once, never during state polling."""
    profiles = []
    for path in sorted(folder.glob("*/profile.jsonc")):
        try:
            profile = illustrated(CHECKER, path)
        except (ValueError, OSError):
            # One damaged profile should not prevent choosing its replacement.
            continue
        profiles.append(profile)
    return {
        "profiles": profiles,
        "selected": selections,
        "defaults": json.loads(DEFAULTS.read_bytes())["remotes"],
    }


def prepare(folder: Path, selections: dict) -> bytes:
    if not selections:
        return b""
    try:
        return pack(CHECKER, folder, selections)
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        raise SettingsError(
            "Check the selected handset, revision and button names. "
            "Each remotes/ folder needs its matching profile and picture."
        ) from error


def revision(dial):
    # A route or pairing change matters even when every pixel remains identical.
    return hashlib.sha256(dial.board.remotes + str(dial.link_revision).encode()).hexdigest()


def view(dial):
    return {"revision": revision(dial), "profiles": drawings(dial.board.remotes)}
