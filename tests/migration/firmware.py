"""Check both final links, the private ABI and the emulator host boundary. Run in the IDF shell."""

import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path

from elftools.elf.elffile import ELFFile

ROOT = Path(__file__).resolve().parents[2]
WORKERS = {
    "owner": {
        "room",
        "app",
        "equipment",
        "dial",
        "direct_control",
        "routing",
        "volume_control",
        "receiver_query",
    },
    "https": {"web", "reports", "credentials"},
    "configuration": {"private_store", "settings", "handsets", "remotes", "wheel_store"},
    "receiver": {"commands", "capture"},
    "television": {"television"},
    "android": {"shield"},
    "assistant": {"assistant", "ha_esp", "discovery", "enrollment"},
    "cast": {"cast"},
}
CLIENTS = {
    "lan": {"identity", "stream", "trust", "websocket"},
    "room_sim": {"scene_planner", "scene_run"},
    "heos": {"observer"},
    "lg_webos": {"webos"},
    "android_tv": {"android_tv", "pairing"},
    "cast_status": {"monitor"},
}
PROFILES = {"live": {"network", "entropy"}, "release": {"board", "installation", "device", "station"}}
EXPORTS = {"pk_query", "pk_init", "pk_step", "pk_frame", "pk_drop"}
TARGET = "riscv32imafc-unknown-none-elf"


def require(value, reason):
    if not value:
        raise ValueError(reason)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def host(files):
    """A regression guard for the reviewed host, not a test of behavior on a physical network."""
    for name, script in files.items():
        if name.endswith(".mjs"):
            require(
                not re.search(
                    r"(?i)\b(python\d*|denon|home_assistant|shield|room_server|"
                    r"controller_url|equipment_service)\b|\.py\b|\bfetch\s*\(|/api/(input|state)",
                    script,
                ),
                f"Review possible host control dependency in {name}",
            )
            if "node:child_process" in script:
                require(name in {"watch.mjs", "disk.mjs", "lan.mjs"}, f"Unreviewed subprocess in {name}")
    require("advanceNetwork" in files["board.mjs"] and "18443" in files["machine.mjs"], "Missing byte relay")
    require("panel(18442" in files["main.mjs"], "Missing emulator panel")


def members(profile, archive):
    names = set(re.findall(r"^esp-idf/main/libmain\.a\(([^)]+)\.cpp\.obj\)", archive, re.MULTILINE))
    for capability, required in {**WORKERS, profile: PROFILES[profile]}.items():
        require(not (required - names), f"Missing {capability} in {profile}: {sorted(required - names)}")
    for component, objects in CLIENTS.items():
        for obj in objects:
            member = f"esp-idf/{component}/lib{component}.a({obj}.cpp.obj)"
            require(member in archive and obj not in names, f"Wrong owner of {obj} in {profile}")
    other = "live" if profile == "release" else "release"
    require(not names.intersection(PROFILES[other]), f"Wrong board ports in {profile}")
    for part in ("esp_idf", "controls", "avr"):
        require(f"libdenon.a({part}.cpp.obj)" in archive, f"Missing receiver {part}")
    owners = set(re.findall(r"^(\S*libpuck_ffi\.a)\(", archive, re.MULTILINE))
    require(len(owners) == 1 and TARGET in next(iter(owners)), f"Wrong controller in {profile}")
    require("puck_policy" in archive, f"Missing live policy in {profile}")


def profile_check(folder, name):
    path = folder / "media_puck.elf"
    image, link = path.with_suffix(".bin"), path.with_suffix(".map")
    require(image.stat().st_mtime_ns >= path.stat().st_mtime_ns, "Stale application image")
    archive = link.read_text(encoding="utf-8", errors="replace").split("Discarded input sections", 1)[0]
    members(name, archive)
    # Checking the symbols alone misses an obsolete owner compiled into
    # a component archive but never pulled into the image.
    commands = json.loads((folder / "compile_commands.json").read_bytes())
    sources = {Path(entry["file"]) for entry in commands}
    for legacy in ("modules/sequencer/sequence.cpp", "modules/ui_volume/volume.cpp"):
        require(not any(src.match(legacy) for src in sources), f"Unused {legacy} compiled in {name}")
    table = json.loads((folder / "controller" / TARGET / "abi.json").read_bytes())
    require({f"pk_{key}" for key in table["exports"]} == EXPORTS, "Unreviewed app entry point")
    attrs = subprocess.check_output(["riscv32-esp-elf-readelf", "-A", path], text=True)
    require("Tag_RISCV_stack_align: 16-bytes" in attrs, "Stack alignment")
    with path.open("rb") as stream:
        elf = ELFFile(stream)
        require(
            elf.elfclass == 32
            and elf.little_endian
            and elf["e_machine"] == "EM_RISCV"
            and elf["e_flags"] & 6 == 2,
            "Expected P4 ILP32F",
        )
        symbols = [
            s.name for s in elf.get_section_by_name(".symtab").iter_symbols() if s["st_shndx"] != "SHN_UNDEF"
        ]
        require(set(table["imports"]) == {"avr_eval"}, "Unexpected native control imports")
        for simulator in (
            "nativePlanner",
            "CompressionGoal",
            "AccessoryButtons",
            "LightingButtons",
            "EquipmentActions",
        ):
            require(not any(simulator in symbol for symbol in symbols), f"Simulator {simulator} in firmware")
        require(any("leafFingerprint" in s for s in symbols), "Missing certificate pinning helper")
        for symbol in EXPORTS | {"pk_avr_eval"}:
            require(symbols.count(symbol) == 1, f"Missing or duplicated {symbol}")
        require(
            not any(re.search(r"__rust_(alloc|dealloc|realloc)|rust_eh_personality", s) for s in symbols),
            "Unexpected allocation or unwind runtime",
        )
        sections = {
            s.name: s.data_size
            for s in elf.iter_sections()
            if s.name in {".flash.text", ".flash.rodata", ".iram0.text", ".dram0.data", ".dram0.bss"}
        }
    size = image.stat().st_size
    # The unsigned board application includes its secure padding. The RSA
    # signature block occupies an additional flash sector on this layout.
    if name == "release":
        require(size % 65536 == 0, "Unsigned release lacks secure padding")
    free = 6 * 1024 * 1024 - size - (4096 if name == "release" else 0)
    require(free >= 0, "Application would not fit both OTA slots")
    print(
        name,
        json.dumps(
            {
                "image": size,
                "free": free,
                "sections": sections,
                "map": sha(link),
                "elf": sha(path),
                "bin": sha(image),
                "abi": table["fingerprint"],
            }
        ),
    )
    return table["fingerprint"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--hardware", type=Path, default=ROOT / "hardware")
    args = parser.parse_args()
    files = {p.name: p.read_text(encoding="ascii") for p in (ROOT / "desktop/firmware/host").glob("*.mjs")}
    host(files)
    for wrong in ["fetch('/api/input')", "import 'equipment_service'", "spawn('python')"]:
        try:
            host({**files, "extra.mjs": wrong})
        except ValueError:
            continue
        raise AssertionError(f"Accepted forbidden import {wrong}")
    fingerprints = {profile_check(args.hardware / f"build-{profile}", profile) for profile in PROFILES}
    require(len(fingerprints) == 1, "Live and release differ in controller ABI")
    csv = (args.hardware / "partitions.csv").read_text(encoding="ascii")
    for slot in ("ota_0", "ota_1"):
        rule = rf"^{slot},\s*app,\s*{slot},[^,]*,\s*6M\s*$"
        require(re.search(rule, csv, re.MULTILINE), f"Check {slot} size")


if __name__ == "__main__":
    main()
