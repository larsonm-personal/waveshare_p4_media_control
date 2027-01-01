"""Build signed update, rebuild and display trials with an ephemeral signing key."""

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

from hardware.release.build import BOARD, build_app
from hardware.release.verify import inspect_app


def python(*args):
    subprocess.run([sys.executable, *args], cwd=BOARD, check=True)


def build(out, profile, version, note, key, suffix=""):
    app, _ = build_app(out, version, note, trial=profile)
    image = out / "media_puck.bin"
    signed = out / ("trial-" + version + suffix + ".bin")
    python("-m", "espsecure", "sign-data", "--version", "2", "--keyfile", key, "--output", signed, image)
    if inspect_app(signed.read_bytes(), signed=True, trial=profile) != app:
        raise ValueError("Unexpected simulator build")
    return signed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true", help="Exercise the Webmin listener on virtual flash")
    args = parser.parse_args()
    profile = "live-trial" if args.live else "ota-simulator"
    out = BOARD / ("build-live-update" if args.live else "build-ota")
    with tempfile.TemporaryDirectory(prefix="puck-trial-") as scratch:
        key = Path(scratch) / "trial.pem"
        python("-m", "espsecure", "generate-signing-key", "--version", "2", key)
        initial = build(out, profile, "1.0.0", "Initial simulator build", key)
        if not args.live:
            build(out, profile, "1.0.0", 'Rebuilt "1.0.0" for the same wheel', key, "-rebuild")
            build(
                out,
                profile,
                "9999.9999.9999",
                "Screen test with the longest version and a full change note",
                key,
            )
        build(out, profile, "1.1.0", "Second simulator build", key)
        # A structurally correct app with a different signer for the rejection check.
        other = Path(scratch) / "other.pem"
        python("-m", "espsecure", "generate-signing-key", "--version", "2", other)
        python(
            "-m",
            "espsecure",
            "sign-data",
            "--version",
            "2",
            "--keyfile",
            other,
            "--output",
            out / "other-key.bin",
            out / "media_puck.bin",
        )
    # Use the same IDF offsets, substituting the signed application for the raw build.
    args = (out / "flash_args").read_text().split()
    args[args.index("media_puck.bin")] = initial.name
    subprocess.run(
        [sys.executable, "-m", "esptool", "--chip", "esp32p4", "merge-bin", "-o", "board-merged.bin", *args],
        cwd=out,
        check=True,
    )


if __name__ == "__main__":
    main()
