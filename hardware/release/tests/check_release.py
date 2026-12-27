"""Rehearse the release recipe with disposable keys and virtual flash only."""

import os
import struct
import subprocess
import sys
from binascii import crc32
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import espsecure
from esptool import FatalError

from hardware.release.build import BOARD, OUT, check_keys, package
from hardware.release.verify import SLOT, verify


def keys(folder, name):
    private = folder / (name + ".pem")
    public = folder / (name + ".pub")
    espsecure.generate_signing_key("2", None, str(private))
    with private.open("rb") as key, public.open("wb") as dest:
        espsecure.extract_public_key("2", key, dest)
    return private, public


def rejected(why, operation, *args):
    try:
        operation(*args)
    except (ValueError, FatalError) as error:
        print("Rejected", why, "-", error)
        return
    raise AssertionError("Accepted " + why)


def boot_test(folder, image, mode, app):
    check = BOARD.parent / "desktop/firmware/tests/updates/check_release.mjs"
    subprocess.run(
        ["node", check, os.environ["ESP_EMU_DIR"], folder / image, mode, app.version, app.build], check=True
    )


def check_serial(folder, recovery, signed, app, public):
    with ZipFile(recovery) as archive:
        assert set(archive.namelist()) == {
            "bootloader/bootloader.bin",
            "partition_table/partition-table.bin",
            "ota_data_initial.bin",
            "media_puck.bin",
            "flash_args",
            "SHA256SUMS",
        }
        for line in archive.read("SHA256SUMS").decode().splitlines():
            digest, name = line.split()
            assert sha256(archive.read(name)).hexdigest() == digest
        archive.extractall(folder)
    subprocess.run(
        [
            sys.executable,
            "-m",
            "esptool",
            "--chip",
            "esp32p4",
            "merge-bin",
            "-o",
            "serial.bin",
            "@flash_args",
        ],
        cwd=folder,
        check=True,
    )
    flash = (folder / "serial.bin").read_bytes()
    assert flash[0x20000:] == signed
    assert flash[0x9000:0x1D000] == b"\xff" * 0x14000
    rejected("merged flash", verify, flash, public)
    boot_test(folder, "serial.bin", "serial", app)

    # Emulate a completed write to slot B. IDF esp_ota_select_entry_t stores
    # sequence number, label, state and CRC32 of the sequence in each sector.
    pending = bytearray(flash.ljust(0x420000, b"\xff") + signed)
    for addr, seq, state in [(0x1D000, 1, 2), (0x1E000, 2, 0)]:  # VALID, NEW
        checksum = crc32(struct.pack("<I", seq), 0xFFFFFFFF)
        struct.pack_into("<I20xII", pending, addr, seq, state, checksum)
    (folder / "pending.bin").write_bytes(pending)
    for mode in ("confirm", "rollback"):
        boot_test(folder, "pending.bin", mode, app)


def check(folder):
    version, note = "0.1.0", 'Offline "board" checks'
    key, public = keys(folder, "trusted")
    _, other = keys(folder, "other")
    rejected("mismatched key pair", check_keys, key, other)
    rejected("key under source control", check_keys, BOARD / "CMakeLists.txt", public)
    image, recovery = package(version, note, key, public, folder)
    renamed = image.rename(folder / "renamed.bin")
    signed = renamed.read_bytes()
    app = verify(signed, public)
    assert (app.version, app.note) == (version, note)
    rejected("unsigned app", verify, (OUT / "media_puck.bin").read_bytes(), public)
    rejected("different signer", verify, signed, other)
    rejected("oversize", verify, signed.ljust(SLOT + 1, b"\xff"), public)
    for label, offset in [("board", 304), ("profile", 336), ("app data", 4096), ("signature", -3500)]:
        damaged = bytearray(signed)
        damaged[offset] ^= 1
        rejected(label, verify, bytes(damaged), public)
    for name in (
        "build-preview/media_puck.bin",
        "build-ota/trial-1.1.0.bin",
        "build/media_puck.bin",
        "build-hid/media_puck.bin",
        "build-step/media_puck.bin",
        "build-denon/media_puck.bin",
    ):
        source = BOARD / name
        if source.is_file():
            rejected(name, verify, source.read_bytes(), public)
    check_serial(folder, recovery, signed, app, public)


if __name__ == "__main__":
    with TemporaryDirectory(prefix="puck-check-") as scratch:
        check(Path(scratch))
    print("Release checks passed. Disposable keys and signed files removed.")
