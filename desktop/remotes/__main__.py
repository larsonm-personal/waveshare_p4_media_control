"""Build a self-contained remote gallery, list actions or import a private trace."""

import argparse
import sys
from pathlib import Path

from .catalog import PROFILES, ROOT, load, preview, validate
from .pack import pack
from .trace import trace


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    binary = "Release/puck_remote_check.exe" if sys.platform == "win32" else "puck_remote_check"
    parser.add_argument("--checker", type=Path, default=ROOT / "build" / binary)
    sub = parser.add_subparsers(required=True, dest="command")
    for name in ("check", "preview", "pack"):
        mode = sub.add_parser(name)
        mode.add_argument("--profiles", type=Path, default=PROFILES)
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
            print(f"{p['id']}: {count} regions, {count - len(gaps)} mapped, {len(gaps)} unavailable")
            if gaps:
                print("  " + ", ".join(gaps))
        if args.command == "preview":
            preview(profiles, args.out)
            print(args.out)
    except (ValueError, KeyError, TypeError, OSError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
