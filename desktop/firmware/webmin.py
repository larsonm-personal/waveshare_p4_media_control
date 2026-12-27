"""Create or check the private webmin.local.json in the current directory."""

import argparse
import base64
import getpass
import hashlib
import hmac
import json
import re
import secrets
import sys
import tempfile
import warnings
from pathlib import Path

FILE = Path("webmin.local.json")
ROUNDS = 600_000


def encode(password, salt):
    digest = hashlib.pbkdf2_hmac("sha256", password, salt.encode("ascii"), ROUNDS)
    return f"pbkdf2_sha256${ROUNDS}${salt}${base64.b64encode(digest).decode('ascii')}"


def unique(fields):
    if len(dict(fields)) != len(fields):
        raise ValueError("Duplicate webmin setting.")
    return dict(fields)


def validate(doc):
    if not isinstance(doc, dict) or set(doc) != {"wifi_ssid", "password_hash"}:
        raise ValueError("Expected only wifi_ssid and password_hash.")
    ssid, record = doc["wifi_ssid"], doc["password_hash"]
    if not isinstance(ssid, str) or not 1 <= len(ssid.encode()) <= 32 or "\0" in ssid:
        raise ValueError("The Wi-Fi name must be 1 to 32 UTF-8 bytes.")
    if not isinstance(record, str) or not re.fullmatch(
        rf"pbkdf2_sha256\${ROUNDS}\$[0-9a-f]{{32}}\$[A-Za-z0-9+/]{{43}}=", record
    ):
        raise ValueError("Invalid webmin password hash.")
    return record


def save(path, ssid, password):
    if not 1 <= len(password) <= 128:
        raise ValueError("Use a nonempty password of at most 128 UTF-8 bytes.")
    settings = {"wifi_ssid": ssid, "password_hash": encode(password, secrets.token_hex(16))}
    validate(settings)
    with tempfile.TemporaryDirectory(dir=path.parent) as folder:
        staged = Path(folder) / path.name
        staged.write_text(json.dumps(settings, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        staged.replace(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--replace", action="store_true", help="Replace existing settings")
    action.add_argument("--check", action="store_true", help="Check the password against the saved file")
    args = parser.parse_args()
    warnings.simplefilter("error", getpass.GetPassWarning)  # Never fall back to echoed input.
    if args.check:
        record = validate(json.loads(FILE.read_text(encoding="utf-8"), object_pairs_hook=unique))
        attempt = getpass.getpass("Webmin password: ").encode()
        if not hmac.compare_digest(record, encode(attempt, record.split("$")[2])):
            raise ValueError("Password did not match.")
        print("Webmin password verified locally.")
        return
    if FILE.exists() and not args.replace:
        raise ValueError("webmin.local.json exists. Use --replace to change it.")
    ssid = input("Configured Wi-Fi name (SSID): ")
    password = getpass.getpass("New webmin password: ").encode()
    if password != getpass.getpass("Repeat webmin password: ").encode():
        raise ValueError("Passwords did not match.")
    save(FILE, ssid, password)
    print("Saved webmin.local.json. Keep it private. No device was updated.")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, EOFError, getpass.GetPassWarning) as exc:
        sys.exit(str(exc))
