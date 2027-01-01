"""Check an existing board storage profile and optional saved eFuse summary offline."""

import argparse
import json
from pathlib import Path


def board_profile(slot):
    if slot is None:
        return "board"
    if type(slot) is not int or slot not in range(6):
        raise ValueError("Expected HMAC slot 0 through 5")
    return f"board-hmac-{slot}"


def check_storage(config, slot):
    """A protected build may never silently fall back to the rehearsal profile."""
    board_profile(slot)
    if not isinstance(config, dict) or config.get("IDF_TARGET") != "esp32p4":
        raise ValueError("Expected the P4 build configuration")
    if config.get("NVS_ENCRYPTION") is not (slot is not None):
        raise ValueError("Unexpected NVS_ENCRYPTION setting")
    if slot is None:
        return
    if config.get("NVS_SEC_KEY_PROTECT_USING_HMAC") is not True:
        raise ValueError("Expected HMAC protection for NVS")
    configured = config.get("NVS_SEC_HMAC_EFUSE_KEY_ID")
    if type(configured) is not int or configured != slot:
        raise ValueError("Storage key slot does not match the build")


def check_summary(report, slot):
    """Inspect protection flags and purpose only. Do not print key contents."""
    if slot is None or not isinstance(report, dict):
        raise ValueError("Expected an eFuse summary and slot")
    board_profile(slot)
    key = report.get(f"BLOCK_KEY{slot}")
    purpose = report.get(f"KEY_PURPOSE_{slot}")
    if (
        not isinstance(purpose, dict)
        or purpose.get("readable") is not True
        or purpose.get("value") != "HMAC_UP"
    ):
        raise ValueError("Expected a provisioned HMAC_UP key in the selected block")
    if purpose.get("writeable") is not False:
        raise ValueError("Key purpose is not locked")
    if not isinstance(key, dict) or key.get("readable") is not False or key.get("writeable") is not False:
        raise ValueError("Key must be both read and write protected")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("config", type=Path, help="ESP-IDF config/sdkconfig.json from the board build")
    parser.add_argument("--hmac-slot", type=int, choices=range(6), required=True)
    parser.add_argument(
        "--summary", type=Path, help="Private local file from the read-only espefuse summary command"
    )
    args = parser.parse_args()
    try:
        check_storage(json.loads(args.config.read_bytes()), args.hmac_slot)
        if args.summary:
            check_summary(json.loads(args.summary.read_bytes()), args.hmac_slot)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Storage check failed. {error}\n")
    print(f"Build matches {board_profile(args.hmac_slot)}.")
    print("Saved protection flags agree." if args.summary else "Device provisioning was not checked.")
    print("No device was accessed. Confirm a protected write and reboot on the actual board.")


if __name__ == "__main__":
    main()
