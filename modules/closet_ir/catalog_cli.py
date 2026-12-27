"""Find and preview OpenInfrared candidates. Only 'fetch' uses the network."""

import argparse
import io
import json
from contextlib import contextmanager
from pathlib import Path
from zipfile import ZipFile

from third_party.python import openinfrared

from . import ir_catalog as catalog
from . import ir_library


@contextmanager
def pinned(path=None):
    """Open the project's checked bytes, never a second read of the cache path."""
    data, revision = openinfrared.read_archive(path or openinfrared.CACHE)
    with ZipFile(io.BytesIO(data)) as archive:
        yield catalog.Catalog(archive, revision)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument(
        "--archive", type=Path, default=openinfrared.CACHE, help="Pinned ZIP in a local cache"
    )
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("fetch", help="Download the archive if needed and verify its digest")
    actions.add_parser("find", help="Search all profile paths").add_argument("terms", nargs="*")
    for name in ("keys", "preview", "save"):
        sub = actions.add_parser(name)
        sub.add_argument("profile", help="Exact path printed by find")
        if name == "keys":
            sub.add_argument("contains", nargs="?", default="")
        else:
            sub.add_argument("button", help="Exact label including case")
        if name == "save":
            sub.add_argument("name", help="New local name such as panasonic.menu")
            sub.add_argument("--library", type=Path, default=ir_library.DEFAULT_PATH)
    args = parser.parse_args(argv)
    if args.action == "fetch":
        openinfrared.fetch(args.archive)
        return {"archive": str(args.archive), "revision": openinfrared.REVISION}
    with pinned(args.archive) as db:
        if args.action == "find":
            return [p for p in db.profiles() if all(t.casefold() in p.casefold() for t in args.terms)]
        entries = db.entries(args.profile)
    if args.action == "keys":
        return {
            key: catalog.caution(args.profile, entry)
            for key, entry in entries.items()
            if args.contains.casefold() in key.casefold()
        }
    if args.button not in entries:
        raise ValueError("Unknown button. Use keys to check spelling and case.")
    entry = entries[args.button]
    result = catalog.preview(args.profile, args.button, entry)
    if args.action == "save":
        if "error" in entry:
            raise ValueError(entry["error"])
        origin = {
            "database": "OpenInfrared",
            "revision": db.revision,
            "license": "GPL-2.0",
            "profile": args.profile,
            "button": args.button,
            "status": result["status"],
            "aliases": result["aliases"],
        }
        ir_library.save_signal(args.name, entry["signal"], args.library, origin=origin)
        result["saved"] = args.name
    return result


if __name__ == "__main__":
    try:
        print(json.dumps(main(), indent=2))
    except (ValueError, OSError) as error:
        raise SystemExit(str(error)) from None
