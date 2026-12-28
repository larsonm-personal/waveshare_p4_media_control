"""Prepare or inspect a serial recovery package without extracting or flashing it."""

import argparse
import json
import os
import sys
from hashlib import sha256
from pathlib import Path
from zipfile import ZIP_DEFLATED, BadZipFile, ZipFile

from esptool import FatalError

from .verify import DRIVE, REMOTES, SECOND_SLOT, SLOT, VOLUME, checked_size, describe, verify

# Layout 3. The recovery recipe may only write these four ranges.
FILES = {
    0x2000: "bootloader/bootloader.bin",
    0x8000: "partition_table/partition-table.bin",
    0x1D000: "ota_data_initial.bin",
    0x20000: "media_puck.bin",
}
SETTINGS = {"flash_mode": "dio", "flash_freq": "80m", "flash_size": "keep"}
OPTIONS = " ".join(f"--{key.replace('_', '-')} {value}" for key, value in SETTINGS.items())
FLASH_ARGS = (OPTIONS + "\n" + "".join(f"{addr:#x} {name}\n" for addr, name in FILES.items())).encode()


def serial_parts(out):
    """Check the build outputs before signing. Never collect an unsigned app."""
    flash = json.loads((out / "flasher_args.json").read_text())
    if {int(k, 0): v for k, v in flash["flash_files"].items()} != FILES:
        raise ValueError("Unexpected serial files or offsets")
    if flash["flash_settings"] != SETTINGS:
        raise ValueError("Unexpected flash settings")

    parts = {name: (out / name).read_bytes() for addr, name in FILES.items() if addr != 0x20000}
    check_parts(parts)
    parts["flash_args"] = FLASH_ARGS
    return parts


def check_parts(parts):
    """The board owns all seven partitions. Only four byte ranges belong in flash_args."""
    if not os.environ.get("IDF_PATH"):
        raise ValueError("Activate ESP-IDF to read the partition table")
    tools = str(Path(os.environ["IDF_PATH"]) / "components/partition_table")
    if tools not in sys.path:
        sys.path.insert(0, tools)
    from gen_esp32part import InputError, PartitionTable

    boot = parts[FILES[0x2000]]
    table = parts[FILES[0x8000]]
    if not 0 < len(boot) <= 0x8000 - 0x2000 or len(table) > 4096:
        raise ValueError("Bootloader or partition table does not fit")
    if checked_size(boot) != len(boot):
        raise ValueError("Unexpected extra data in bootloader")
    if parts[FILES[0x1D000]] != b"\xff" * 8192:
        raise ValueError("Expected fresh OTA selection data")

    try:
        partitions = PartitionTable.from_binary(table)
    except InputError as error:
        raise ValueError("Damaged partition table") from error
    layout = [(p.name, p.type, p.subtype, p.offset, p.size) for p in partitions]
    if layout != [
        ("nvs", 1, 0x02, 0x009000, 0x14000),
        ("otadata", 1, 0x00, 0x01D000, 0x02000),
        ("phy_init", 1, 0x01, 0x01F000, 0x01000),
        ("ota_0", 0, 0x10, 0x020000, SLOT),
        ("ota_1", 0, 0x11, SECOND_SLOT, SLOT),
        ("update", 1, 0x81, DRIVE, VOLUME),
        ("remotes", 1, 0x40, REMOTES, 256 * 1024),
    ]:
        raise ValueError("Partition table does not match layout 3")
    if any(p.get_flags_list() for p in partitions) or partitions.to_binary() != table:
        raise ValueError("Unexpected partition flags or table contents")


def checksums(files):
    return "".join(f"{sha256(data).hexdigest()}  {name}\n" for name, data in files.items()).encode()


def write_serial(path, parts, signed):
    files = {**parts, FILES[0x20000]: signed}
    with ZipFile(path, "x", compression=ZIP_DEFLATED) as archive:
        for name, data in files.items():
            archive.writestr(name, data)
        archive.writestr("SHA256SUMS", checksums(files))


def verify_serial(path, public_key):
    """Check the copy, recovery recipe and signed application. Trust the ZIP source separately."""
    limits = {
        FILES[0x2000]: 0x6000,
        FILES[0x8000]: 4096,
        FILES[0x1D000]: 8192,
        "flash_args": len(FLASH_ARGS),
        FILES[0x20000]: SLOT,
        "SHA256SUMS": 1024,
    }
    with ZipFile(path) as archive:
        if sorted(archive.namelist()) != sorted(limits):
            raise ValueError("Expected one copy of each serial package file")
        for name, limit in limits.items():
            if not 0 < archive.getinfo(name).file_size <= limit:
                raise ValueError(f"Unexpected size for {name}")
        files = {name: archive.read(name) for name in limits}
    sums = files.pop("SHA256SUMS")
    if sorted(sums.splitlines()) != sorted(checksums(files).splitlines()):
        raise ValueError("Serial package checksums differ")
    if files["flash_args"] != FLASH_ARGS:
        raise ValueError("Unexpected serial recovery instructions")
    check_parts(files)
    app = verify(files[FILES[0x20000]], public_key)
    return app, files


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--public-key", type=Path, required=True)
    args = parser.parse_args()
    try:
        app, files = verify_serial(args.archive, args.public_key)
        describe(app, files[FILES[0x20000]])
        print("Only the app is signed. Use a trusted copy of the full package.")
        for address, name in FILES.items():
            print(f"0x{address:07x}  {len(files[name]):>9,} bytes  {name}")
    except (OSError, ValueError, BadZipFile, RuntimeError, FatalError) as error:
        parser.exit(1, f"Recovery package rejected. {error}\n")
