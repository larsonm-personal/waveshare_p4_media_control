"""Compare boot selection data and both complete application slots in two raw P4 flash captures."""

import argparse
from hashlib import sha256
from pathlib import Path

from .bundle import checked_layout

FLASH_BYTES = 32 * 1024 * 1024


def fingerprints(path):
    with path.open("rb") as flash:
        if flash.seek(0, 2) != FLASH_BYTES:
            raise ValueError("Expected a 32 MiB raw flash capture starting at address zero")
        flash.seek(0x8000)
        partitions = checked_layout(flash.read(0xC00))
        hashes = {}
        for part in partitions:
            if part.name not in ("otadata", "ota_0", "ota_1"):
                continue
            flash.seek(part.offset)
            data = flash.read(part.size)
            if len(data) != part.size:
                raise ValueError(f"Short read in {part.name}")
            hashes[part.name] = sha256(data).hexdigest()
        return hashes


def compare(before, after):
    if before.samefile(after):
        raise ValueError("Supply two separate captures")
    baseline = fingerprints(before)
    result = fingerprints(after)
    changed = []
    for name, digest in baseline.items():
        if result[name] == digest:
            print(f"{name} unchanged  {digest}")
        else:
            print(f"{name} changed    {digest} -> {result[name]}")
            changed.append(name)
    if changed:
        raise ValueError("Flash changed in " + ", ".join(changed))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    args = parser.parse_args()
    try:
        compare(args.before, args.after)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Slot check failed. {error}\n")


if __name__ == "__main__":
    main()
