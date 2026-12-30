"""Build-time checks for the self-contained P4 using loopback equipment only."""

import argparse
import os
import subprocess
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


def check(emulator, firmware, *, timing=False, combined=False, dial=False, outages=False, recovery=None):
    def run(name, *args):
        print(f"Checking {name}...", flush=True)
        script = ROOT / "tests" / "standalone" / (name + ".mjs" if "/" in name else f"check_{name}.mjs")
        command = ["node", script, emulator, firmware, *args]
        if dial:
            command.append("--dial")
        if timing:
            command.append("--timing")
        subprocess.run(
            command,
            check=True,
            timeout=720 if outages or recovery else 480 if timing or combined else 240,
            cwd=ROOT,
        )

    with TemporaryDirectory() as scratch:
        folder = Path(scratch)
        tv = fixture(folder, "tv", ec.generate_private_key(ec.SECP256R1()))
        shield = fixture(folder, "android-tv", rsa.generate_private_key(65537, 2048))
        if outages or recovery:
            run("transport")
        if recovery:
            run("trial/https", recovery, *tv)
            run("shield", *shield, "--combined", *tv, "--leases")
            return
        if outages:
            other_tv = fixture(folder, "other-tv", ec.generate_private_key(ec.SECP256R1()))
            other_shield = fixture(folder, "other-android-tv", rsa.generate_private_key(65537, 2048))
            run("identity", *tv, *other_tv)
            run("heos")
            run("shield", *shield, "--outages", "--replacement", *other_shield)
            run("recovery", *tv)
            return
        if combined:
            run("shield", *shield, "--combined", *tv)
            return
        if timing:
            for name in ("level", "discovery", "assistant"):
                run(name)
            run("room", *tv)
            run("scenes", *tv)
            run("shield", *shield)
            return
        run("usb")
        run("access")
        run("panel")
        run("view")
        run("editor")
        run("export")
        run("remotes")
        run("activation")
        run("receiver")
        run("compression")
        run("level")
        run("discovery")
        run("room", *tv)
        run("ownership", *tv)
        run("scenes", *tv)
        run("assistant")
        run("shield", *shield)
        if os.name == "nt":
            run("host")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("emulator")
    parser.add_argument("firmware")
    parser.add_argument("--timing", action="store_true", help="Measure peer paths on a PUCK_TIMING image")
    parser.add_argument("--combined", action="store_true", help="Stress all four peers with two viewers")
    parser.add_argument("--dial", action="store_true", help="Use the lighter viewer in the combined workload")
    parser.add_argument(
        "--outages", action="store_true", help="Study server restarts, changed devices and missing replies"
    )
    parser.add_argument(
        "--recovery", type=Path, help="Trial-only build-recovery/fixtures with temporary certificates"
    )
    options = parser.parse_args()
    if options.recovery and (options.timing or options.combined or options.dial or options.outages):
        parser.error("--recovery requires the separate emulator trial image")
    if options.outages and (options.combined or options.timing or options.dial):
        parser.error("--outages is a separate equipment check")
    if options.dial and not options.combined:
        parser.error("--dial requires --combined")
    check(**vars(options))
