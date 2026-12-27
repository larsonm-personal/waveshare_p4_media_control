"""Prepare an optional remote partition alongside the room's editable files."""

import hashlib
import json
import stat
import subprocess
from contextlib import contextmanager
from pathlib import Path

from desktop.remotes.catalog import PROFILES, illustrated
from desktop.remotes.pack import drawings, pack

from ..errors import SettingsError
from ..paths import ROOT
from .usb_files import publish

CHECKER = ROOT / "build/Release/puck_remote_check.exe"
DEFAULTS = ROOT / "src/defaults"
STOCK = {path.parent.name: path.parent for path in PROFILES.glob("*/profile.jsonc")}
PAIR = ("face.svg", "profile.jsonc")


def publish_profiles(folder: Path) -> None:
    """Repair the stock templates. Preserve edited layouts and private additions."""
    for name, source in STOCK.items():
        target = folder / name
        # A missing half of an edited pair is an incomplete import. Never
        # silently combine it with the other half from the factory.
        seed = (
            not any((target / filename).exists() for filename in PAIR)
            and not (target / "profile.template.jsonc").exists()
        )
        target.mkdir(parents=True, exist_ok=True)
        for filename in PAIR:
            file = source / filename
            content = file.read_bytes()
            publish(target / (file.stem + ".template" + file.suffix), content, locked=True)
            live = target / file.name
            if seed:
                publish(live, content)
            elif live.is_file() and not live.stat().st_mode & stat.S_IWRITE:
                live.chmod(stat.S_IREAD | stat.S_IWRITE)


def _pair(folder):
    return [(folder / name).read_bytes() if (folder / name).is_file() else None for name in PAIR]


def _version(live, stock):
    # Distinguish a missing file from an empty file. Recheck both the previewed
    # factory copy and the user's files before replacing any edits.
    parts = [hashlib.sha256(data).hexdigest() if data is not None else "-" for data in live + stock]
    return ":".join(parts)


def _originals(folder):
    originals = {}
    for name, source in STOCK.items():
        try:
            live, stock = _pair(folder / name), _pair(source)
            if live != stock:
                originals[name] = {
                    "version": _version(live, stock),
                    "profile": illustrated(CHECKER, source / "profile.jsonc", variants=True),
                }
        except (ValueError, OSError):
            continue
    return originals


@contextmanager
def restore_files(folder, selections, restore):
    """Publish only the stock pairs explicitly previewed for the saved remotes."""
    changes = []
    for name, version in restore.items():
        if name not in STOCK or not any(choice["profile"] == name for choice in selections.values()):
            raise SettingsError("Select the original handset before restoring its files.")
        target = folder / name
        if target.resolve().parent != folder.resolve() or target.is_symlink() or target.is_junction():
            raise SettingsError("Restore into a handset folder under remotes/.")
        live, stock = _pair(target), _pair(STOCK[name])
        if _version(live, stock) != version:
            raise SettingsError("Handset files changed. Reopen Remote layouts before restoring.")
        for filename, previous, original in zip(PAIR, live, stock, strict=True):
            if previous != original:
                changes.append((target / filename, previous, original))

    written = []
    try:
        for path, previous, original in changes:
            publish(path, original)
            written.append((path, previous))
        yield
    except (SettingsError, OSError):
        for path, previous in reversed(written):
            if previous is None:
                path.unlink(missing_ok=True)
            else:
                publish(path, previous)
        raise


def selection(wheel: dict) -> dict:
    return {
        "remotes": wheel.get("remotes", {}),
        "roku_ir": wheel.get("roku_ir"),
        "remote_min_button_px": wheel["display"]["remote_min_button_px"],
    }


def menu(folder: Path, selected: dict) -> dict:
    """The unlock-protected editor loads pictures once, never during state polling."""
    profiles = []
    for path in sorted(folder.glob("*/profile.jsonc")):
        try:
            profile = illustrated(CHECKER, path, variants=True)
        except (ValueError, OSError):
            # One damaged profile should not prevent choosing its replacement.
            continue
        profiles.append(profile)
    return {
        "profiles": profiles,
        "originals": _originals(folder),
        "selected": selected,
        "defaults": selection(
            {
                **json.loads((DEFAULTS / "room.json").read_bytes()),
                "display": json.loads((DEFAULTS / "display.json").read_bytes()),
            }
        ),
    }


def prepare(folder: Path, selections: dict, restore=()) -> bytes:
    if not selections:
        return b""
    try:
        return pack(CHECKER, folder, selections, sources=dict.fromkeys(restore, PROFILES))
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
