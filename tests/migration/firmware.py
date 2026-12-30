"""Check both final links, the generated SDK headers and the emulator host boundary. Run in the IDF shell."""

import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path

from elftools.elf.elffile import ELFFile

ROOT = Path(__file__).resolve().parents[2]
COMMON = {"identity", "controls", "graphics", "storage", "heap", "task", "web", "mdns", "http"}
PROFILES = {"live": {"cable"}, "release": {"ota", "fat", "station", "usb"}}
TARGET = "riscv32imafc-esp-espidf"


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


def members(profile, report):
    archive = report.split("Discarded input sections", 1)[0]
    product = "libpuck_product.a"
    owners = set(re.findall(r"^(\S.*?libpuck_product\.a)\(", archive, re.MULTILINE))
    require(len(owners) == 1 and TARGET in next(iter(owners)), f"Wrong Rust target in {profile}")
    table = report.partition("Cross Reference Table")[2]
    require(table, f"Missing cross-references in {profile}")
    entry = re.search(r"^app_main\s+(.+)$", table, re.MULTILINE)
    require(entry and product in entry[1], f"Rust must own app_main in {profile}")
    names = set(re.findall(r"^esp-idf/main/libmain\.a\(([^)]+)\.c\.obj\)", archive, re.MULTILINE))
    expected = COMMON | PROFILES[profile]
    require(names == expected, f"Unexpected or missing {profile} adapters: {names ^ expected}")
    require("libpuck_ffi.a" not in report and "libdenon.a(" not in report, "Obsolete native owner")


def profile_check(folder, name):
    path = folder / "media_puck.elf"
    image, link = path.with_suffix(".bin"), path.with_suffix(".map")
    require(image.stat().st_mtime_ns >= path.stat().st_mtime_ns, "Stale application image")
    report = link.read_text(encoding="utf-8", errors="replace")
    members(name, report)
    commands = json.loads((folder / "compile_commands.json").read_bytes())
    adapters = set()
    for command in commands:
        src = Path(command["file"])
        if src.match("rust/bridge/*") or src.match("hardware/main/*"):
            require(src.suffix == ".c", f"Unexpected native application source {src.name}")
            adapters.add(src.stem)
    require(adapters == COMMON | PROFILES[name], f"Check native sources in {name}: {adapters}")
    header = folder / "esp-idf/main/media_sdk.h"
    require(header.is_file(), "Missing generated SDK declarations")
    require("media_test_frame" in header.read_text(encoding="ascii"), "Stale generated header")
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
        for symbol in ("app_main", "media_task_entry", "media_http_method", "media_heap", "media_lv_widget"):
            require(symbols.count(symbol) == 1, f"Missing or duplicated {symbol}")
        require(not {"pk_step", "pk_init", "pk_frame", "pk_avr_eval"}.intersection(symbols), "Old controller")
        probes = {
            "__wrap_esp_async_color_convert",
            "__wrap_esp_lv_adapter_register_display",
            "__wrap_ppa_do_blend",
            "__wrap_ppa_do_fill",
        }
        require(
            not probes.intersection(symbols) and not any(s.startswith("media_gfx_") for s in symbols),
            "Physical display instrumentation must stay out of ordinary images",
        )
        require(("media_emu_start" in symbols) == (name == "live"), "Emulator relay profile")
        require(("media_lv_panel" in symbols) == (name == "release"), "Physical display profile")
        require(("media_usb_event" in symbols) == (name == "release"), "Hardware USB profile")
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
                "sdk_header": sha(header),
            }
        ),
    )
    return sha(header)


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
    require(len(fingerprints) == 1, "Live and release differ in generated SDK declarations")
    csv = (args.hardware / "partitions.csv").read_text(encoding="ascii")
    for slot in ("ota_0", "ota_1"):
        rule = rf"^{slot},\s*app,\s*{slot},[^,]*,\s*6M\s*$"
        require(re.search(rule, csv, re.MULTILINE), f"Check {slot} size")


if __name__ == "__main__":
    main()
