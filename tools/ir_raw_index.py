"""Build optional raw IR search packs from the verified local archive only."""

import argparse
import struct
import zlib
from pathlib import Path

from modules.closet_ir.catalog_cli import pinned

DENON = "AV Receiver/Denon/DNK-04-01"
LG = "TV/LG/NEC-04"
PANASONIC = "DVD/Panasonic/PAN-B0-00"
MAGIC = b"OIRRAW01"
LICENSE = b"GPL-2.0\0"
MAX_BYTES = 32 * 1024 * 1024


def text(value, limit):
    raw = value.encode("utf-8")
    if not raw.strip(b" ") or len(raw) > limit or any(c < 32 or c == 127 for c in raw):
        raise ValueError(f"Unrepresentable catalog name {value!r}")
    return struct.pack("<H", len(raw)) + raw


def family(name, entries):
    frames = [entry for key, entry in entries.items() if "signal" in entry and entry["labels"][0] == key]
    data = bytearray(text(name, 512))
    data.extend(struct.pack("<H", len(frames)))
    for entry in frames:
        timings = entry["signal"]["timings_us"]
        data.extend(struct.pack("<H", len(timings)))
        for pulse in timings:
            value = abs(pulse)
            data.extend(struct.pack("<H", value) if value < 65536 else struct.pack("<HI", 0, value))
        labels = entry["labels"]
        data.extend(struct.pack("<H", len(labels)))
        for label in labels:
            # Keep the frame, but never turn a blank/control label into a named key.
            if not label.strip(" ") or any(ord(c) < 32 or ord(c) == 127 for c in label):
                data.extend(b"\0\0")
            else:
                data.extend(text(label, 256))
    return data


def build(db, profiles):
    if not 1 <= len(profiles) <= 8192:
        raise ValueError("Expected 1 to 8192 profiles")
    payload = bytearray(struct.pack("<I", len(profiles)))
    for name in profiles:
        payload.extend(family(name, db.entries(name)))
        if len(payload) + 64 > MAX_BYTES:
            raise ValueError("Select a smaller catalog")
    header = MAGIC + db.revision.encode("ascii") + LICENSE
    return header + struct.pack("<II", len(payload), zlib.crc32(payload)) + payload


def selection(db, sample):
    if sample == "small":
        return [DENON]
    profiles = db.profiles()
    if sample == "large":
        # Include all three reference searches and preserve the pinned tie order.
        chosen = [p for p in profiles if p.startswith(("AV Receiver/Denon/", "DVD/Panasonic/", "TV/LG/"))]
        extra = [p for p in profiles if p not in chosen]
        chosen.extend(extra[: 256 - len(chosen)])
        return sorted(chosen, key=str.casefold)
    return profiles


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path, help="New output directory for the pack and notice")
    cli.add_argument("--archive", type=Path)
    subset = cli.add_mutually_exclusive_group()
    subset.add_argument("--sample", choices=["small", "large", "all"], default="small")
    subset.add_argument("--contains", help="Pack only profiles whose paths contain this text")
    args = cli.parse_args()
    with pinned(args.archive) as db:
        if args.contains is None:
            profiles = selection(db, args.sample)
        else:
            profiles = [p for p in db.profiles() if args.contains.casefold() in p.casefold()]
        data = build(db, profiles)
        args.directory.mkdir(parents=True, exist_ok=False)
        (args.directory / "LICENSE.txt").write_bytes(db.license_bytes())
        (args.directory / "index.bin").write_bytes(data)
        if args.contains is None and args.sample != "all":
            # Two public test frames for the separate emulator probe only.
            keys = db.entries(DENON)
            example = [keys[k]["signal"]["timings_us"] for k in ("INFO / OSD", "RETURN / BACK")]
            (args.directory / "probe.bin").write_bytes(struct.pack("<182i", *example[0], *example[1]))
        print(f"{db.revision} {len(profiles)} profiles {len(data)} bytes")


if __name__ == "__main__":
    main()
