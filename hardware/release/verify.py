"""Inspect the embedded release record and verify one signed board app offline."""

import argparse
import re
import struct
from dataclasses import dataclass
from datetime import UTC, datetime
from hashlib import sha256
from io import BytesIO
from pathlib import Path

import espsecure
from esptool import FatalError
from esptool.bin_image import LoadFirmwareImage

SLOT = 6 * 1024 * 1024
VOLUME = 10 * 1024 * 1024
SECOND_SLOT = 0x20000 + SLOT
DRIVE = SECOND_SLOT + SLOT
REMOTES = DRIVE + VOLUME
RECORD = struct.Struct("<4s6H32s16s12s24s60s")  # firmware::Release
STAMP = "%Y-%m-%d %H:%M UTC"


@dataclass(frozen=True)
class App:
    version: str
    elf: bytes
    board: str
    profile: str
    channel: str
    built: str
    note: str
    sdk: str

    @property
    def build(self):
        return self.elf.hex()[:12]


def validate_text(version, note):
    if not re.fullmatch(r"[0-9]{1,4}\.[0-9]{1,4}\.[0-9]{1,4}", version):
        raise ValueError("Use three numeric version components of up to four digits each")
    if not re.fullmatch(r"[ -~]{0,59}", note):
        raise ValueError("Use up to 59 printable ASCII characters for the change summary")


def text(raw):
    value, end, _ = raw.partition(b"\0")
    if not end or not re.fullmatch(rb"[ -~]*", value):
        raise ValueError("Invalid text in release record")
    return value.decode("ascii")


def checked_size(data):
    """Length through the SDK digest, excluding any trailing signature."""
    image = LoadFirmwareImage("esp32p4", data)
    if (
        image.chip_id != 0x12
        or not image.append_digest
        or image.stored_digest != image.calc_digest
        or image.checksum != image.calculate_checksum()
    ):
        raise ValueError("Damaged or incompatible P4 image")
    return image.data_length + len(image.stored_digest)


def inspect_app(data, *, signed, trial=None):
    """Check identity and SDK image structure. No trust until verify() succeeds."""
    if not 288 + RECORD.size <= len(data) <= SLOT:
        raise ValueError("App does not fit a 6 MiB slot or lacks a release record")
    if (
        data[0] != 0xE9
        or data[12:14] != b"\x12\x00"
        or data[32:36] != b"\x32\x54\xcd\xab"
        or text(data[80:112]) != "media_puck"
    ):
        raise ValueError("Expected a media_puck ESP32-P4 application")
    tag, fmt, size, layout, low, high, reserved, *fields = RECORD.unpack_from(data, 288)
    if (tag, fmt, size, layout, low, high, reserved) != (b"PCK1", 1, RECORD.size, 3, 1, 1, 0):
        raise ValueError("Missing or incompatible PCK1 record at byte 288")
    board, profile, channel, built, note = map(text, fields)
    if board != "Waveshare P4 Knob 1.75":
        raise ValueError("Wrong board")
    if trial is not None:
        compatible = trial in ("ota-simulator", "live-trial") and (profile, channel) == (trial, "Test")
    else:
        compatible = channel == "Stable" and re.fullmatch(r"board(?:-hmac-[0-5])?", profile)
    if not compatible:
        raise ValueError("Wrong profile or channel")
    app = App(text(data[48:80]), data[176:208], board, profile, channel, built, note, text(data[144:176]))
    validate_text(app.version, note)
    datetime.strptime(built, STAMP).replace(tzinfo=UTC)
    size = checked_size(data)
    if signed:
        # IDF's software-only mode trusts the first signature. Refuse extra blocks.
        sector = espsecure.SECTOR_SIZE
        if (
            len(data) != size + sector
            or size % sector
            or data[size : size + 2] != b"\xe7\x02"
            or data[size + espsecure.SIG_BLOCK_SIZE :] != b"\xff" * (sector - espsecure.SIG_BLOCK_SIZE)
        ):
            raise ValueError("Expected one RSA signature sector")
    elif len(data) != size or size + espsecure.SECTOR_SIZE > SLOT:
        raise ValueError("Unexpected trailing bytes or no space for a signature")
    return app


def verify(data, public_key):
    app = inspect_app(data, signed=True)
    with public_key.open("rb") as key:
        espsecure.verify_signature(
            version="2", hsm=False, hsm_config=None, keyfile=key, datafile=BytesIO(data)
        )
    return app


def describe(app, data):
    print(f"Signature verified for Media puck {app.version}  {app.build}  {app.built}")
    print(f"{app.board}  {app.profile}  {app.channel}  IDF {app.sdk}")
    print(f"Layout 3  Settings 1  {len(data):,} bytes  SHA-256 {sha256(data).hexdigest()}")
    if app.note:
        print(app.note)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("--public-key", required=True, type=Path)
    args = parser.parse_args()
    try:
        data = args.app.read_bytes()
        describe(verify(data, args.public_key), data)
    except (ValueError, OSError, FatalError) as error:
        parser.exit(1, f"Release rejected. {error}\n")
