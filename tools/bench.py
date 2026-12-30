"""Build the opt-in native benchmark and compare it with a saved run."""

import argparse
import hashlib
import json
import math
import platform
import struct
import subprocess
import sys
import tomllib
from datetime import UTC, datetime
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[1]


def cache(folder):
    entries = {}
    for line in (folder / "CMakeCache.txt").read_text(encoding="utf-8").splitlines():
        if line and not line.startswith(("#", "//")) and "=" in line:
            key, value = line.split("=", 1)
            entries[key.split(":")[0]] = value
    return entries


def code_bytes(path):
    # ESP32-P4 uses little-endian ELF32. Count allocated executable sections,
    # including IRAM, excluding debug data and non-code flash assets.
    with path.open("rb") as stream:
        header = stream.read(52)
        if header[:6] != b"\x7fELF\x01\x01" or header[18:20] != b"\xf3\x00":
            raise ValueError(f"Expected a P4 ELF in {path}")
        offset = struct.unpack_from("<I", header, 32)[0]
        size, count = struct.unpack_from("<HH", header, 46)
        if size != 40 or not count or offset < 52:
            raise ValueError(f"Invalid section table in {path}")
        stream.seek(offset)
        sections = struct.iter_unpack("<10I", stream.read(size * count))
        total = sum(row[5] for row in sections if row[1] == 1 and row[2] & 6 == 6)
        if not total or stream.tell() != offset + size * count:
            raise ValueError(f"Missing code or truncated section table in {path}")
        return total


def firmware(folder, profile):
    image, elf = (folder / f"media_puck.{ext}" for ext in ("bin", "elf"))
    flags = cache(folder)
    option = "PUCK_BOARD_RELEASE" if profile == "release" else "PUCK_LIVE_ROOM"
    if (
        flags.get(option) != "ON"
        or flags.get("IDF_TARGET") != "esp32p4"
        or (profile == "live" and flags.get("PUCK_BOARD_RELEASE") == "ON")
    ):
        raise ValueError(f"Wrong firmware profile in {folder}")
    # The probes add code, static storage or a different display backend.
    # Keep their sizes out of the six-case reference run.
    if profile == "live":
        for option in ("PUCK_TIMING", "PUCK_CHECK_ADAPTERS"):
            if flags.get(option, "").upper() not in {"", "OFF", "0", "NO", "FALSE", "N"}:
                raise ValueError(f"Rebuild the ordinary live image with {option}=OFF in {folder}")
    elif flags.get("PUCK_GRAPHICS", "off") != "off":
        raise ValueError(f"Rebuild the ordinary release image with PUCK_GRAPHICS=off in {folder}")
    if image.stat().st_mtime_ns < elf.stat().st_mtime_ns:
        raise ValueError(f"Rebuild the outdated image in {folder}")
    data = image.read_bytes()
    if not data:
        raise ValueError(f"Empty image in {folder}")
    date = datetime.fromtimestamp(image.stat().st_mtime, UTC).isoformat(timespec="seconds")
    print(f"{profile} image built {date} (existing artifacts)")
    return {
        "code": code_bytes(elf),
        "image": len(data),
        "built": date,
        "sha256": hashlib.sha256(data).hexdigest(),
    }


def measure(build):
    config = cache(build)
    multi = bool(config.get("CMAKE_CONFIGURATION_TYPES"))
    if not multi and config.get("CMAKE_BUILD_TYPE") != "Release":
        raise ValueError("Configure the native build for Release")
    subprocess.run(
        [config["CMAKE_COMMAND"], "--build", build, "--config", "Release", "--target", "puck_bench"],
        check=True,
    )
    exe = "puck_bench.exe" if sys.platform == "win32" else "puck_bench"
    program = (build / "Release" if multi else build) / exe
    samples = json.loads(subprocess.check_output([program.resolve()]))
    workspace = ROOT / "rust"
    release = tomllib.loads((workspace / "Cargo.toml").read_text(encoding="ascii"))["profile"]["release"]
    rustc = subprocess.check_output(["rustc", "--version"], cwd=workspace, text=True).strip()
    host = [
        platform.system(),
        platform.machine(),
        platform.processor(),
        config["CMAKE_GENERATOR"],
        config["CMAKE_C_FLAGS_RELEASE"],
        config["CMAKE_CXX_FLAGS_RELEASE"],
        rustc,
        release,
    ]
    images = {}
    for name in ("live", "release"):
        folder = ROOT / "hardware" / f"build-{name}"
        if (folder / "media_puck.bin").exists():
            images[name] = firmware(folder, name)
        else:
            print(f"{name} image absent, skipping size")
    return {"version": 2, "host": host, "samples_us": samples, "firmware": images}


def metrics(snapshot):
    for case, samples in snapshot["samples_us"].items():
        if len(samples) != 9 or not all(math.isfinite(t) and t > 0 for t in samples):
            raise ValueError(f"Invalid timing samples for {case}")
        yield case + " us", median(samples)
    for profile, entry in snapshot["firmware"].items():
        for key in ("code", "image"):
            if not isinstance(entry[key], int) or entry[key] <= 0:
                raise ValueError(f"Invalid {profile} size")
            yield f"{profile} {key} B", entry[key]


def compare(current, baseline):
    if baseline is not None:
        if current["host"] != baseline["host"] or current["version"] != baseline["version"]:
            raise ValueError("Incompatible benchmark version, host or build settings")
        previous = dict(metrics(baseline))
        if dict(metrics(current)).keys() != previous.keys():
            raise ValueError("Different cases or firmware profiles. Check both builds.")
        for name, entry in current["firmware"].items():
            if entry["sha256"] == baseline["firmware"][name]["sha256"]:
                print(f"{name} uses the same image bytes as the baseline")
    print(f"{'Metric':<24} {'Before':>13} {'Now':>13} {'Delta':>11} {'Change':>9}")
    flagged = False
    for label, now in metrics(current):
        timing = label.endswith(" us")
        digits = 2 if timing else 0
        before = difference = change = "-"
        warning = ""
        if baseline is not None:
            prev = previous[label]
            delta = (now - prev) / prev
            before = f"{prev:,.{digits}f}"
            difference = f"{now - prev:+,.{digits}f}"
            change = f"{delta:+.1%}" if abs(delta) >= 0.0005 or not delta else "<0.05%"
            if delta > (0.15 if timing else 0.02):
                warning = " CHECK"
                flagged = True
        print(f"{label:<24} {before:>13} {now:>13,.{digits}f} {difference:>11} {change:>9}{warning}")
    return flagged


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--build", type=Path, default=ROOT / "build", help="configured native CMake directory"
    )
    parser.add_argument("--save", type=Path, help="write a new JSON snapshot")
    parser.add_argument("--compare", type=Path, help="flag growth over 15%% in time or 2%% in bytes")
    args = parser.parse_args()
    baseline = json.loads(args.compare.read_text(encoding="utf-8")) if args.compare else None
    if args.compare and not isinstance(baseline, dict):
        parser.error("Invalid benchmark snapshot")
    current = measure(args.build)
    flagged = compare(current, baseline)
    if args.save:
        with args.save.open("x", encoding="utf-8", newline="\n") as file:
            file.write(json.dumps(current, indent=2) + "\n")
    return int(flagged)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError, struct.error, subprocess.CalledProcessError) as error:
        sys.exit(f"Benchmark failed: {error}")
