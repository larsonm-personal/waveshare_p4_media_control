"""Build-time checks for the self-contained P4 using loopback equipment only."""

import os
import subprocess
import sys
from datetime import UTC, datetime, timedelta
from pathlib import Path
from tempfile import TemporaryDirectory

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, rsa

ROOT = Path(__file__).resolve().parents[3]


def fixture(folder, name, key):
    """A new TLS identity per test. No test keys enter a firmware build."""
    subject = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, name)])
    now = datetime.now(UTC)
    cert = (
        x509.CertificateBuilder()
        .subject_name(subject)
        .issuer_name(subject)
        .public_key(key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(now - timedelta(minutes=1))
        .not_valid_after(now + timedelta(days=1))
        .sign(key, hashes.SHA256())
    )
    public = folder / (name + ".crt")
    private = folder / (name + ".key")
    public.write_bytes(cert.public_bytes(serialization.Encoding.PEM))
    private.write_bytes(
        key.private_bytes(
            serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()
        )
    )
    return public, private


def check(emulator, firmware):
    def run(name, *args):
        print(f"Checking {name}...", flush=True)
        script = ROOT / "tests" / "standalone" / f"check_{name}.mjs"
        subprocess.run(["node", script, emulator, firmware, *args], check=True, timeout=240, cwd=ROOT)

    with TemporaryDirectory() as scratch:
        folder = Path(scratch)
        run("usb")
        run("access")
        run("panel")
        run("editor")
        run("remotes")
        run("receiver")
        run("discovery")
        tv = fixture(folder, "tv", ec.generate_private_key(ec.SECP256R1()))
        run("room", *tv)
        run("scenes", *tv)
        run("assistant")
        run("shield", *fixture(folder, "android-tv", rsa.generate_private_key(65537, 2048)))
        if os.name == "nt":
            run("host")


if __name__ == "__main__":
    check(*sys.argv[1:])
