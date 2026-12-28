"""Build a self-contained remote gallery, list actions or import a private trace."""

import argparse
import json
import sqlite3
import sys
from pathlib import Path

from modules.closet_ir import ir_library, ir_pack, ir_trial

from . import infrared
from .catalog import PROFILES, ROOT, load, preview, validate
from .pack import ROLES, pack
from .trace import trace


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    binary = "Release/puck_remote_check.exe" if sys.platform == "win32" else "puck_remote_check"
    parser.add_argument("--checker", type=Path, default=ROOT / "build" / binary)
    sub = parser.add_subparsers(required=True, dest="command")
    for name in ("check", "preview", "pack", "bind-ir"):
        mode = sub.add_parser(name)
        mode.add_argument("--profiles", type=Path, default=PROFILES)
        if name in ("check", "bind-ir"):
            mode.add_argument("--archive", type=Path, help="Verify labels against the pinned local ZIP")
        if name == "bind-ir":
            mode.add_argument("--role", required=True, choices=ROLES)
            mode.add_argument("--room", type=Path, required=True)
            mode.add_argument("--emitter", required=True)
            mode.add_argument("--mode", required=True, choices=["ir_only", "ip_first"])
            mode.add_argument("--library", type=Path, default=ir_library.DEFAULT_PATH)
            mode.add_argument("--journal", type=Path, default=ir_trial.DEFAULT_JOURNAL)
            mode.add_argument("trials", type=int, nargs="+", help="Worked trial IDs for one handset")
        if name == "preview":
            mode.add_argument("--out", type=Path, default=ROOT / "build" / "remotes.html")
        if name == "pack":
            mode.add_argument("--room", type=Path, default=ROOT / "src/defaults/room.json")
            mode.add_argument("--out", type=Path, default=ROOT / "build/remotes.bin")
    import_file = sub.add_parser("trace")
    import_file.add_argument("annotation", type=Path)
    import_file.add_argument("photo", type=Path)
    import_file.add_argument("folder", type=Path, help="New profile folder named for the handset ID")
    import_file.add_argument("--name", required=True)
    import_file.add_argument(
        "--like", type=Path, help="Take labels and actions for matching IDs from this profile"
    )
    import_file.add_argument("--device", required=True, choices=["receiver", "tv", "disc", "shield"])
    args = parser.parse_args()
    if not args.checker.is_file():
        parser.error("Build puck_remote_check first or supply --checker PATH")
    try:
        if args.command == "trace":
            print(
                trace(
                    args.checker, args.annotation, args.photo, args.folder, args.device, args.name, args.like
                )
            )
            return
        if args.command == "bind-ir":
            selected = ir_pack.select(args.trials, args.library, args.journal)
            entry = infrared.propose(
                args.checker,
                args.profiles,
                args.room,
                args.role,
                args.emitter,
                args.mode,
                selected,
                args.archive,
            )
            print(json.dumps(entry, indent=2))
            return
        if args.command == "pack":
            choices = validate(args.checker, args.room.read_bytes(), "--room")
            data = pack(args.checker, args.profiles, choices)
            args.out.parent.mkdir(exist_ok=True, parents=True)
            args.out.write_bytes(data)
            print(f"{len(choices)} handsets, {len(data)} bytes in {args.out}")
            return
        profiles = load(args.checker, args.profiles)
        for p in profiles:
            gaps = [b["id"] for b in p["buttons"] if "unavailable" in b]
            count = len(p["buttons"])
            ip = sum("ip" in b for b in p["buttons"])
            refs = [b for b in p["buttons"] if "ir" in b]
            restricted = sum(not b["ir_allowed"] for b in refs)
            tentative = sum("uncertainty" in b["ir"] for b in refs)
            print(
                f"{p['id']}: {count} regions, {count - len(gaps)} mapped, {len(gaps)} unavailable, "
                f"{ip} IP commands, {len(refs)} IR references "
                f"({restricted} reference only, {tentative} tentative)"
            )
            if gaps:
                print("  " + ", ".join(gaps))
        if args.command == "check" and args.archive:
            infrared.check(profiles, args.archive)
        if args.command == "preview":
            preview(profiles, args.out)
            print(args.out)
    except (ValueError, KeyError, TypeError, OSError, sqlite3.Error) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
