"""Build-time checks for the self-contained P4 using loopback equipment only."""

import argparse
import hashlib
import os
import subprocess
from datetime import UTC, datetime, timedelta
from functools import cache
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[3]


def fixture(folder, name):
    """A new TLS identity per test. No test keys enter a firmware build."""
    from cryptography import x509
    from cryptography.hazmat.primitives import hashes, serialization
    from cryptography.hazmat.primitives.asymmetric import ec, rsa

    if name.endswith("android-tv"):
        key = rsa.generate_private_key(65537, 2048)
    else:
        key = ec.generate_private_key(ec.SECP256R1())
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


# One ordered plan drives both the full suite and individual cases.
HOST_ONLY = {"transport", "usb", "wiring", "rehearsal", "sessions"}
LIVE = (
    "usb",
    "wiring",
    "access",
    "local",
    "panel",
    "view",
    "display",
    "editor",
    "settings",
    "guide",
    "pairing",
    "routes",
    "export",
    "remotes",
    "lg",
    "panasonic",
    "ir_learning",
    "ir_dial",
    "ir_review",
    "ir_session",
    "activation",
    "receiver",
    "receiver_power",
    "idle",
    "compression",
    "level",
    "discovery",
    "room",
    "ownership",
    "scenes",
    "cutover",
    "assistant",
    "shield",
    "shield_handset",
    "shield_route",
    "keyboard",
) + (("host", "virtual", "evening", "rehearsal", "sessions") if os.name == "nt" else ())


def suite(options):
    if options.endurance:
        return ("endurance",)
    if options.updates:
        return ("firmware",)
    if options.recovery:
        return (
            "transport",
            "provision",
            "https",
            "shield",
            "webmin-access",
            "lease-heap",
            "receiver-heap",
            "recovery-report",
        )
    if options.outages:
        return ("transport", "identity", "heos", "shield", "recovery")
    if options.combined:
        return ("shield",)
    if options.timing:
        return ("level", "discovery", "assistant", "room", "scenes", "shield")
    return LIVE


def select(options):
    available = suite(options)
    if options.case is None:
        return available
    if not options.case or set(options.case).difference(available):
        raise ValueError(f"Invalid selection {options.case!r}. Choose from {', '.join(available)}")
    return tuple(name for name in available if name in options.case)


def script(name):
    folder = ROOT / "tests" / "standalone"
    if name in ("https", "endurance", "webmin-access", "lease-heap", "receiver-heap", "recovery-report"):
        return folder / "trial" / f"{name}.mjs"
    if name == "keyboard":
        name = "shield"
    return folder / f"check_{name}.mjs"


def require(path):
    if not path.is_file() or not path.stat().st_size:
        raise ValueError(f"Missing or empty input {path}")


def first_app(data):
    # Locate OTA slot zero in the merged image, independent of its filename.
    for offset in range(0x8000, 0x8C00, 32):
        entry = data[offset : offset + 32]
        if entry[:2] != b"\xaa\x50":
            break
        if entry[2:4] == b"\x00\x10":
            start = int.from_bytes(entry[4:8], "little")
            size = int.from_bytes(entry[8:12], "little")
            return data[start : start + size]
    raise ValueError("Expected a merged image containing OTA slot zero")


def update_profile(app):
    # PCK1 profile field. The display notes and filenames are not identities.
    if app[288:292] == b"PCK1":
        return app[336:352].rstrip(b"\0")
    return None


def inspect_image(image, expected):
    require(image)
    data = image.read_bytes()
    print(f"Image {image.name} SHA-256 {hashlib.sha256(data).hexdigest()}", flush=True)
    app = first_app(data)
    if (
        app[:1] != b"\xe9"
        or app[32:36] != b"\x32\x54\xcd\xab"
        or app[80:112].rstrip(b"\x00") != b"media_puck"
        or b"Webmin ready" not in app
        or b"Cannot initialize virtual link" not in app
    ):
        raise ValueError("Expected a merged live media puck image")
    markers = {
        b"Trial lease ": "recovery",
        b"X-Puck-Timing": "timing",
    }
    profiles = [name for marker, name in markers.items() if marker in app]
    profile = update_profile(app)
    if profile is not None:
        if profile != b"live-trial":
            raise ValueError("Unsupported update profile for ESP-EMU")
        profiles.append("updates")
    if not profiles:
        profiles.append("live")
    if profiles != [expected]:
        raise ValueError(f"Expected {expected} image, detected {profiles}")
    print(f"Profile {expected} inferred from binary. Source freshness unverified.", flush=True)
    if expected == "updates":
        for file in ("trial-1.0.0.bin", "trial-1.1.0.bin", "other-key.bin"):
            require(image.with_name(file))
        if app != image.with_name("trial-1.0.0.bin").read_bytes():
            raise ValueError("Initial signed app differs from the merged image")
        for name in ("trial-1.1.0.bin", "other-key.bin"):
            with image.with_name(name).open("rb") as file:
                header = file.read(352)
            if update_profile(header) != profile or header[48:80].rstrip(b"\0") != b"1.1.0":
                raise ValueError(f"Wrong update fixture {name}")
    return app


def preflight(options, names):
    for name in names:
        require(script(name))
    if HOST_ONLY.issuperset(names):
        return
    if not options.emulator or not options.firmware:
        raise ValueError("emulator and firmware paths are required for guest checks")
    for file in ("pkg/esp_emu.js", "pkg/esp_emu_bg.wasm", "vendor/esp_cosim_pb.js", "cosim.js"):
        require(options.emulator / "www" / file)
    if "https" in names:
        for label in ("valid", "expired", "wrong", "renewed"):
            for suffix in ("pem", "key"):
                require(options.recovery / f"{label}.{suffix}")
    if options.updates:
        profile = "updates"
    elif options.recovery or options.endurance:
        profile = "recovery"
    elif options.timing:
        profile = "timing"
    else:
        profile = "live"
    app = inspect_image(options.firmware, profile)
    if "https" in names:
        ca = options.recovery / "trial_ca.pem"
        require(ca)
        if ca.read_bytes().strip() not in app:
            raise ValueError("Recovery fixtures do not match the image trust root")


def arguments(options, name, identity):
    args = []
    if name in (
        "guide",
        "pairing",
        "routes",
        "receiver_power",
        "lg",
        "room",
        "ownership",
        "scenes",
        "cutover",
        "recovery",
        "identity",
        "endurance",
    ):
        args.extend(identity("tv"))
    if name == "identity":
        args.extend(identity("other-tv"))
    elif name == "https":
        args.extend((options.recovery, *identity("tv")))
    elif name == "endurance":
        args.append(options.endurance)
    elif name in ("pairing", "shield_handset"):
        args.extend(identity("android-tv"))
    elif name == "shield_route":
        args.extend((*identity("android-tv"), *identity("tv")))
    elif name == "keyboard":
        args.extend((*identity("android-tv"), "--keyboard"))
    elif name == "shield":
        args.extend(identity("android-tv"))
        if options.outages:
            args.extend(("--outages", "--replacement", *identity("other-android-tv")))
        elif options.combined or options.recovery:
            args.extend(("--combined", *identity("tv")))
            if options.recovery:
                args.append("--leases")
    if options.viewer_sockets:
        args.extend(("--viewer-sockets", options.viewer_sockets))
    if options.dial:
        args.append("--dial")
    if options.timing:
        args.append("--timing")
    return args


def check(options):
    names = select(options)
    print("Selected " + ", ".join(names), flush=True)
    preflight(options, names)
    timeout = 240
    if options.endurance:
        timeout = {"cut": 900, "smoke": 900, "repeat": 7200, "overnight": 9 * 3600}[options.endurance]
    elif options.updates:
        timeout = 1200
    elif options.outages or options.recovery:
        timeout = 720
    elif options.timing or options.combined:
        timeout = 480

    with TemporaryDirectory() as scratch:

        @cache
        def identity(label):
            return fixture(Path(scratch), label)

        for name in names:
            started = monotonic()
            result = "FAILED"
            evidence = None
            try:
                args = [] if name in HOST_ONLY else [options.emulator, options.firmware]
                args.extend(arguments(options, name, identity))
                if name == "endurance":
                    run = uuid4().hex
                    args.append(run)
                    evidence = ROOT / "build" / "endurance" / run
                print(f"Checking {name}...", flush=True)
                subprocess.run(
                    ["node", script(name), *args],
                    check=True,
                    timeout=360 if name in ("virtual", "evening") else timeout,
                    cwd=ROOT,
                )
                result = "PASS"
            except (KeyboardInterrupt, subprocess.TimeoutExpired, subprocess.CalledProcessError) as error:
                if evidence is not None and evidence.is_dir():
                    # The child cannot catch a forced termination on every platform.
                    if isinstance(error, KeyboardInterrupt):
                        reason = "cancelled"
                    elif isinstance(error, subprocess.TimeoutExpired):
                        reason = "runner timeout"
                    elif error.returncode < 0 or error.returncode > 128:
                        reason = "external stop"
                    else:
                        reason = "child error"
                    (evidence / "exit.txt").write_text(reason, encoding="ascii")
                raise
            finally:
                print(f"{result} {name} host {monotonic() - started:.2f} s", flush=True)


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("emulator", type=Path, nargs="?")
    parser.add_argument("firmware", type=Path, nargs="?")
    parser.add_argument(
        "--case", action="append", help="Exact case name in this suite. Repeat to select more."
    )
    parser.add_argument("--list", action="store_true", help="List selected cases without booting")
    parser.add_argument("--timing", action="store_true", help="Measure peer paths on a PUCK_TIMING image")
    parser.add_argument("--combined", action="store_true", help="Stress all four peers with two viewers")
    parser.add_argument(
        "--viewer-sockets", choices=("1", "6"), help="Run six logins on one or six connections in --combined"
    )
    parser.add_argument("--dial", action="store_true", help="Use the lighter viewer in the combined workload")
    parser.add_argument(
        "--outages", action="store_true", help="Study server restarts, changed devices and missing replies"
    )
    parser.add_argument(
        "--recovery", type=Path, help="Trial-only build-recovery/fixtures with temporary certificates"
    )
    parser.add_argument(
        "--updates", action="store_true", help="Use the signed Webmin trial and adjacent test images"
    )
    parser.add_argument(
        "--endurance",
        choices=("cut", "smoke", "repeat", "overnight"),
        help="Exercise a single boot of a PUCK_NETWORK_TRIAL image with loopback fixtures",
    )
    options = parser.parse_args(argv)
    if options.endurance and any(
        (options.timing, options.combined, options.dial, options.outages, options.recovery, options.updates)
    ):
        parser.error("--endurance runs separately on the isolated network trial image")
    if options.updates and (
        options.timing or options.combined or options.dial or options.outages or options.recovery
    ):
        parser.error("--updates requires the dedicated build-live-update image")
    if options.recovery and (options.timing or options.combined or options.dial or options.outages):
        parser.error("--recovery requires the separate emulator trial image")
    if options.outages and (options.combined or options.timing or options.dial):
        parser.error("--outages is a separate equipment check")
    if options.viewer_sockets and not options.combined:
        parser.error("--viewer-sockets requires --combined")
    if options.dial and not options.combined:
        parser.error("--dial requires --combined")
    return options


if __name__ == "__main__":
    options = parse_args()
    try:
        if options.list:
            print(*select(options), sep="\n")
        else:
            check(options)
    except ModuleNotFoundError as error:
        raise SystemExit(f"{error}. Run TLS cases with the ESP-IDF Python environment.") from error
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error)) from error
