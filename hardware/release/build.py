"""Build and sign the factory board application. Never flashes a board."""

import argparse
import json
import os
import subprocess
import sys
from datetime import UTC, datetime
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from esptool import FatalError

from .bundle import serial_parts, write_serial
from .storage import board_profile, check_storage
from .verify import STAMP, describe, inspect_app, validate_text, verify

BOARD = Path(__file__).resolve().parents[1]
OUT = BOARD / "build-release"


BLE = {
    "off": [],
    "input": ["ble-input", "board-ble"],
    "output": ["ble-output", "board-ble"],
    "dual-experimental": ["ble-input", "ble-output", "board-ble"],
}


def board_output(slot, ble="off"):
    board_profile(slot)
    if ble not in BLE:
        raise ValueError("Unknown Bluetooth variant")
    if ble != "off":
        return BOARD / ("build-ble" if slot is None else f"build-ble-hmac-{slot}")
    return OUT if slot is None else BOARD / f"build-release-hmac-{slot}"


def build_app(out, version, note, *, trial=None, graphics="off", hmac_slot=None, ble="off"):
    validate_text(version, note)
    expected = board_profile(hmac_slot)
    if ble != "off" and (trial or graphics != "off" or out != board_output(hmac_slot, ble)):
        raise ValueError("Use a separate board build for Bluetooth")
    if trial and hmac_slot is not None:
        raise ValueError("Simulator builds cannot select a hardware slot")
    out.mkdir(exist_ok=True)
    # The same version may be rebuilt without CMake reconfiguration.
    stamp = datetime.now(UTC).strftime(STAMP)
    header = f'#define PUCK_BUILD_UTC "{stamp}"\n#define PUCK_BUILD_NOTE {json.dumps(note)}\n'
    (out / "release_info.h").write_text(header, encoding="ascii")
    idf = Path(os.environ["IDF_PATH"]) / "tools/idf.py"
    profiles = {
        None: ["PUCK_BOARD_RELEASE"],
        "ota-simulator": ["PUCK_OTA_DEMO"],
        "live-trial": ["PUCK_LIVE_ROOM", "PUCK_LIVE_UPDATE_TRIAL"],
    }
    subprocess.run(
        [
            sys.executable,
            idf,
            "-B",
            out.name,
            *(flag for name in profiles[trial] for flag in ("-D", f"{name}=ON")),
            "-D",
            f"PUCK_GRAPHICS={graphics}",
            "-D",
            f"PUCK_BOARD_BLE={ble}",
            "-D",
            f"PUCK_HMAC_SLOT={'none' if hmac_slot is None else hmac_slot}",
            "-D",
            f"PUCK_OTA_VERSION={version}",
            "build",
        ],
        cwd=BOARD,
        check=True,
    )
    data = (out / "media_puck.bin").read_bytes()
    app = inspect_app(data, signed=False, trial=trial)
    if not trial and app.profile != expected:
        raise ValueError("Storage profile does not match this release")
    if (app.version, app.built, app.note) != (version, stamp, note):
        raise ValueError("Embedded release details do not match this build")
    if app.elf != sha256((out / "media_puck.elf").read_bytes()).digest():
        raise ValueError("App does not match the build ELF")
    return app, data


def check_config(out, hmac_slot=None):
    config = json.loads((out / "config/sdkconfig.json").read_text())
    required = {
        "IDF_TARGET": "esp32p4",
        "ESP_BOARD_NAME": "esp32_p4_knob_touch_amoled_1_75",
        "ESPTOOLPY_FLASHSIZE": "32MB",
        "SECURE_SIGNED_ON_UPDATE_NO_SECURE_BOOT": True,
        "SECURE_SIGNED_APPS_RSA_SCHEME": True,
        "BOOTLOADER_APP_ROLLBACK_ENABLE": True,
        "SECURE_BOOT_BUILD_SIGNED_BINARIES": False,
        "SECURE_BOOT": False,
        "SECURE_FLASH_ENC_ENABLED": False,
        "MBEDTLS_HAVE_TIME_DATE": True,
        "LWIP_DHCP_GET_NTP_SRV": True,
    }
    for name, value in required.items():
        if config.get(name) != value:
            raise ValueError(f"Unexpected board configuration for {name}")
    check_storage(config, hmac_slot)
    return config


def check_board_inputs(out, *, graphics="off", ble="off"):
    """Keep the virtual board and its example credentials out of signed board builds."""
    project = json.loads((out / "project_description.json").read_bytes())
    try:
        board = Path(project["project_path"])
        generated = Path(project["build_dir"])
        components = project["build_component_info"].values()
        sources = {Path(name) for component in components for name in component["sources"]}
    except (KeyError, TypeError, AttributeError) as error:
        raise ValueError("Missing ESP-IDF component sources") from error
    bridge = board.parent / "rust/bridge"
    required = {"controls.c", "station.c", "ota.c", "usb.c", "web.c", "storage.c"}
    if any(bridge / name not in sources for name in required):
        raise ValueError("Missing board SDK adapter in ESP-IDF sources")
    if bridge / "cable.c" in sources:
        raise ValueError("Emulator UART adapter in board release")
    features = (generated / "puck-features.txt").read_text().strip().split(",")
    expected = ["board", "graphics"]
    instrumented = graphics != "off"
    if instrumented:
        expected.append("panel-stats")
    if sorted(features) != sorted(expected + BLE[ble]):
        raise ValueError("Unexpected Rust features for board release")
    if (board / "main/physical/graphics.c" in sources) != instrumented:
        raise ValueError("Unexpected panel instrumentation in board sources")
    cache = (generated / "CMakeCache.txt").read_text(encoding="utf-8").splitlines()
    if f"PUCK_GRAPHICS:STRING={graphics}" not in cache:
        raise ValueError("Unexpected board graphics variant")
    if (bridge / "bluetooth.c" in sources) != (ble != "off"):
        raise ValueError("Unexpected board Bluetooth adapter")
    if f"PUCK_BOARD_BLE:STRING={ble}" not in cache:
        raise ValueError("Unexpected board Bluetooth variant")
    # IDF lists EMBED_TXTFILES as generated assembly, including the SDK
    # simulator's example keys and the isolated recovery trust root.
    examples = {"cacert.pem.S", "servercert.pem.S", "prvtkey.pem.S", "trial_ca.pem.S"}
    for source in sources:
        if source.is_relative_to(board.parent) and "tests" in source.relative_to(board.parent).parts:
            raise ValueError(f"Test input {source.name} found in board release")
        if source.parent == generated and source.name in examples:
            raise ValueError(f"Test input {source.name} found in board release")


def check_keys(key, public_key):
    if key.resolve(strict=True).is_relative_to(BOARD.parent):
        raise ValueError("Keep the private signing key outside the repository")
    trusted = serialization.load_pem_public_key(public_key.read_bytes())
    if not isinstance(trusted, rsa.RSAPublicKey) or trusted.key_size != 3072:
        raise ValueError("Expected an RSA-3072 public key")
    private = serialization.load_pem_private_key(key.read_bytes(), password=None)
    if private.public_key().public_numbers() != trusted.public_numbers():
        raise ValueError("Signing key does not match the trusted public key")


def package(version, note, key, public_key, dest, *, graphics="off", hmac_slot=None, ble="off"):
    check_keys(key, public_key)
    out = board_output(hmac_slot, ble)
    app, data = build_app(out, version, note, graphics=graphics, hmac_slot=hmac_slot, ble=ble)
    config = check_config(out, hmac_slot)
    check_board_inputs(out, graphics=graphics, ble=ble)
    if not config.get("NVS_ENCRYPTION"):
        print("Protected storage disabled. This image cannot save or use Wi-Fi credentials.", file=sys.stderr)
    parts = serial_parts(out)

    # Sign exactly the bytes inspected, even if another build starts.
    with TemporaryDirectory() as tmp:
        raw, result = Path(tmp) / "app.bin", Path(tmp) / "signed.bin"
        raw.write_bytes(data)
        subprocess.run(
            [
                sys.executable,
                "-m",
                "espsecure",
                "sign-data",
                "--version",
                "2",
                "--keyfile",
                key,
                "--output",
                result,
                raw,
            ],
            check=True,
        )
        signed = result.read_bytes()
    if verify(signed, public_key) != app or not signed.startswith(data):
        raise ValueError("Signed app differs from the build")

    prefix = f"media-puck-{version}-{app.build}"
    if hmac_slot is not None:
        prefix += f"-hmac-{hmac_slot}"
    if ble != "off":
        prefix += "-ble-" + ble
    dest.mkdir(parents=True, exist_ok=True)
    image, recovery = dest / (prefix + ".bin"), dest / (prefix + "-serial.zip")
    if image.exists() or recovery.exists():
        raise ValueError(f"Release {prefix} already exists")
    write_serial(recovery, parts, signed)
    with image.open("xb") as file:
        file.write(signed)
    describe(app, signed)
    print("Application", image)
    print("Initial installation and serial recovery", recovery)
    return image, recovery


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version")
    parser.add_argument("--note", default="")
    parser.add_argument("--key", type=Path, required=True, help="External private PEM")
    parser.add_argument("--public-key", type=Path, required=True, help="Trusted public PEM")
    parser.add_argument(
        "--graphics",
        choices=["off"]
        + [layout + suffix for layout in ("50", "96", "128", "direct", "full") for suffix in ("", "-ppa")],
        default="off",
        help="Instrument a physical display trial (normally off)",
    )
    parser.add_argument(
        "--hmac-slot",
        type=int,
        choices=range(6),
        help="Use this already provisioned and protected HMAC_UP slot for encrypted settings",
    )
    parser.add_argument("--ble", choices=BLE, default="off", help="Physical Bluetooth trial role")
    args = parser.parse_args()
    try:
        destination = "releases" if args.graphics == "off" else "graphics-" + args.graphics
        if args.ble != "off":
            destination = "bluetooth-" + args.ble
        package(
            args.version,
            args.note,
            args.key,
            args.public_key,
            board_output(args.hmac_slot, args.ble) / destination,
            ble=args.ble,
            graphics=args.graphics,
            hmac_slot=args.hmac_slot,
        )
    except (OSError, ValueError, TypeError, FatalError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Release failed. {error}\n")
