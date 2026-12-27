"""Prepare serial installation files without merging over saved data."""

import json
import os
import sys
from hashlib import sha256
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from .verify import SLOT, checked_size

# Layout 2. The recovery recipe may only write these four ranges.
FILES = {
    0x2000: "bootloader/bootloader.bin",
    0x8000: "partition_table/partition-table.bin",
    0x1D000: "ota_data_initial.bin",
    0x20000: "media_puck.bin",
}


def serial_parts(out):
    """Check the build outputs before signing. Never collect an unsigned app."""
    sys.path.insert(0, str(Path(os.environ["IDF_PATH"]) / "components/partition_table"))
    from gen_esp32part import PartitionTable

    flash = json.loads((out / "flasher_args.json").read_text())
    if {int(k, 0): v for k, v in flash["flash_files"].items()} != FILES:
        raise ValueError("Unexpected serial files or offsets")
    options = "--flash-mode dio --flash-freq 80m --flash-size keep"
    if flash["flash_settings"] != {"flash_mode": "dio", "flash_freq": "80m", "flash_size": "keep"}:
        raise ValueError("Unexpected flash settings")

    parts = {name: (out / name).read_bytes() for addr, name in FILES.items() if addr != 0x20000}
    boot = parts[FILES[0x2000]]
    table = parts[FILES[0x8000]]
    if not 0 < len(boot) <= 0x8000 - 0x2000 or len(table) > 4096:
        raise ValueError("Bootloader or partition table does not fit")
    if checked_size(boot) != len(boot):
        raise ValueError("Unexpected extra data in bootloader")
    if parts[FILES[0x1D000]] != b"\xff" * 8192:
        raise ValueError("Expected fresh OTA selection data")

    layout = [(p.name, p.type, p.subtype, p.offset, p.size) for p in PartitionTable.from_binary(table)]
    if layout != [
        ("nvs", 1, 0x02, 0x009000, 0x14000),
        ("otadata", 1, 0x00, 0x01D000, 0x02000),
        ("phy_init", 1, 0x01, 0x01F000, 0x01000),
        ("ota_0", 0, 0x10, 0x020000, SLOT),
        ("ota_1", 0, 0x11, 0x420000, SLOT),
        ("update", 1, 0x81, 0x820000, 8 * 1024 * 1024),
    ]:
        raise ValueError("Partition table does not match layout 2")
    lines = [options] + [f"{addr:#x} {name}" for addr, name in FILES.items()]
    parts["flash_args"] = ("\n".join(lines) + "\n").encode()
    return parts


def write_serial(path, parts, signed):
    files = {**parts, FILES[0x20000]: signed}
    with ZipFile(path, "x", compression=ZIP_DEFLATED) as archive:
        for name, data in files.items():
            archive.writestr(name, data)
        sums = "".join(f"{sha256(data).hexdigest()}  {name}\n" for name, data in files.items())
        archive.writestr("SHA256SUMS", sums)
