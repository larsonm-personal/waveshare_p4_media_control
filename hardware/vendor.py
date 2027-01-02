"""Build a pinned Waveshare diagnostic outside the checkout. Never access a serial port."""

import argparse
import hashlib
import io
import json
import os
import subprocess
import sys
import tarfile
from pathlib import Path

import yaml
from esptool import FatalError

from .release.partitions import checked_partitions
from .release.verify import checked_size, text

ROOT = Path(__file__).resolve().parents[1]
PINS = json.loads((ROOT / "third_party/versions.json").read_bytes())["github"]
BOARD = "esp32_p4_knob_touch_amoled_1_75"
# CMake project names embedded in the pinned examples' app descriptors.
EXAMPLES = {
    "01_system_info": "01_system_info",
    "02_buttons": "02_buttons",
    "03_wifi": "peripheral_test_03_wifi",
    "07_limit_switches": "07_limit_switches",
    "10_qmi8658": "10_qmi8658",
    "11_display_touch": "peripheral_11_display_touch",
    "15_lvgl_demo_v9": "lvgl_demo_v9",
}


def prepare(folder, example):
    # git archive also works with the common-only sparse clone from setup.ps1.
    checkout = Path(os.environ["WAVESHARE_KNOB_DIR"]).resolve()
    if folder.is_relative_to(ROOT) or folder.is_relative_to(checkout):
        raise ValueError("Choose a new directory outside both source trees")
    folder.mkdir(parents=True, exist_ok=False)
    tree = PINS["waveshare"]["ref"] + ":examples/esp-idf"
    data = subprocess.check_output(
        ["git", "-C", str(checkout), "archive", "--format=tar", tree, "common", example]
    )
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        archive.extractall(folder, filter="data")


def check_image(kind, data, example, info):
    if checked_size(data) != len(data):
        raise ValueError("Missing or incomplete " + kind)
    # ESP-IDF image header, then esp_app_desc_t after the first segment header.
    if int.from_bytes(data[15:17], "little") != 301 or int.from_bytes(data[17:19], "little") != 399:
        raise ValueError("Unexpected chip revision range in " + kind)
    if kind == "app" and (
        data[32:36] != b"\x32\x54\xcd\xab"
        or text(data[80:112]) != EXAMPLES[example]
        or text(data[144:176]) != info["git_revision"]
    ):
        raise ValueError("Image does not match the diagnostic or SDK")


def check_layout(args, config, images):
    """Cross-check the flash recipe, generated boot settings and binary table."""
    boot = args["bootloader"]
    table = args["partition-table"]
    app = args["app"]
    names = {boot["file"], table["file"], app["file"]}
    if len(names) != 3 or names != images.keys():
        raise ValueError("Expected only the diagnostic bootloader, partition table and app")
    boot_offset = int(boot["offset"], 0)
    table_offset = int(table["offset"], 0)
    if (
        boot_offset != config["BOOTLOADER_OFFSET_IN_FLASH"]
        or table_offset != config["PARTITION_TABLE_OFFSET"]
        or boot_offset + len(images[boot["file"]]) > table_offset
    ):
        raise ValueError("Bootloader or partition table disagrees with the build configuration")
    partitions = checked_partitions(images[table["file"]], table_offset)
    apps = [p for p in partitions if p.type == 0]
    if (
        len(apps) != 1
        or apps[0].subtype != 0
        or int(app["offset"], 0) != apps[0].offset
        or len(images[app["file"]]) > apps[0].size
    ):
        raise ValueError("Diagnostic app does not match the factory partition")


def check_commands(out, args, config):
    """Check the full esptool commands printed by the pinned IDF build."""
    settings = {
        "flash_mode": config["ESPTOOLPY_FLASHMODE"],
        "flash_freq": config["ESPTOOLPY_FLASHFREQ"],
        "flash_size": config["ESPTOOLPY_FLASHSIZE"],
    }
    if settings["flash_size"] != "32MB" or args["flash_settings"] != settings:
        raise ValueError("Unexpected diagnostic flash settings")

    # JSON and the response files order the same three options differently.
    # Require exactly one of each option and no extra writes.
    options = {"--" + key.replace("_", "-"): value for key, value in settings.items()}
    count = 2 * len(options)

    def matches(tokens):
        if (
            not isinstance(tokens, list)
            or len(tokens) != count
            or not all(isinstance(t, str) for t in tokens)
        ):
            return False
        return dict(zip(tokens[::2], tokens[1::2], strict=True)) == options

    if not matches(args["write_flash_args"]):
        raise ValueError("Unexpected write_flash_args in diagnostic recipe")
    files = [
        args[kind][field] for kind in ("bootloader", "partition-table", "app") for field in ("offset", "file")
    ]
    for name in ("flash_args", "flash_project_args"):
        tokens = (out / name).read_text(encoding="ascii").split()
        if not matches(tokens[:count]) or tokens[count:] != files:
            raise ValueError(f"{name} disagrees with the checked diagnostic recipe")


def read_build(project):
    out = project / "build"
    info = json.loads((out / "project_description.json").read_bytes())
    recipe = (out / "flasher_args.json").read_bytes()
    args = json.loads(recipe)
    config = json.loads((out / "config/sdkconfig.json").read_bytes())
    if info["target"] != "esp32p4" or info["git_revision"] != PINS["esp_idf"]["ref"]:
        raise ValueError("Expected the pinned ESP-IDF and ESP32-P4 target")
    if config["ESP_BOARD_NAME"] != BOARD:
        raise ValueError("Unexpected Waveshare board")
    components = yaml.safe_load((project / "dependencies.lock").read_bytes())["dependencies"]
    if int(info["min_rev"]) != 301 or int(info["max_rev"]) != 399:
        raise ValueError("Expected a P4 v3.1 through v3.99 diagnostic")
    files = {}
    images = {}
    end = 0
    for offset, name in sorted(args["flash_files"].items(), key=lambda item: int(item[0], 0)):
        path = (out / name).resolve()
        if name in files or not path.is_relative_to(out.resolve()):
            raise ValueError("Unexpected file outside the build directory")
        data = path.read_bytes()
        start = int(offset, 0)
        if not data or start < end or start + len(data) > 32 * 1024 * 1024:
            raise ValueError("Empty, overlapping or oversized diagnostic range")
        end = start + len(data)
        images[name] = data
        files[name] = {"offset": offset, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
    for kind in ("bootloader", "app", "partition-table"):
        name = args[kind]["file"]
        if name not in files or files[name]["offset"] != args[kind]["offset"]:
            raise ValueError("Unexpected flash mapping for " + kind)
        if kind != "partition-table":
            check_image(kind, images[name], project.name, info)
    check_layout(args, config, images)
    check_commands(out, args, config)
    record = {
        "example": project.name,
        "board": BOARD,
        "waveshare": PINS["waveshare"]["ref"],
        "idf": info["git_revision"],
        "components": {name: entry["version"] for name, entry in components.items() if "/" in name},
        "target": info["target"],
        "min_revision": int(info["min_rev"]),
        "max_revision": int(info["max_rev"]),
        "flash_settings": args["flash_settings"],
        "recipe_sha256": hashlib.sha256(recipe).hexdigest(),
        "files": files,
    }
    return record, images


def check_saved(project, manifest, *, emulate=False):
    record, images = read_build(project)
    if record != json.loads(manifest.read_bytes()):
        raise ValueError("Diagnostic files or build details changed")
    print("Diagnostic files match the build record.", flush=True)
    if not emulate:
        return
    # Send only the bytes already checked. Never execute a saved flash command
    # or leave a merged image that could be mistaken for a recovery package.
    flash = bytearray()
    for name, part in record["files"].items():
        offset = int(part["offset"], 0)
        flash.extend(b"\xff" * (offset - len(flash)))
        flash.extend(images[name])
    runner = ROOT / "desktop/firmware/tests/check_vendor.mjs"
    subprocess.run(["node", runner, os.environ["ESP_EMU_DIR"], project.name], input=flash, check=True)


def retry_linker_script(out):
    # With a long IDF path cmd.exe can truncate the fragment list yet report
    # success. Replay only IDF's generator via CreateProcess, without cmd.exe.
    script = out / "esp-idf/esp_system/ld/sections.ld"
    batches = list((out / "CMakeFiles").glob("sections.ld-*.bat"))
    if script.exists() or not script.with_suffix(".ld.in").exists() or len(batches) != 1:
        return False
    for line in batches[0].read_text(encoding="utf-8").splitlines():
        if len(line) <= 8191 or "/tools/ldgen/ldgen.py" not in line:
            continue
        _, marker, args = line.partition(" --config ")
        if marker and "--fragments-list " in args and "--output " in args:
            generator = Path(os.environ["IDF_PATH"]) / "tools/ldgen/ldgen.py"
            command = subprocess.list2cmdline([sys.executable, str(generator)])
            print("Retrying the long IDF linker script command outside cmd.exe")
            subprocess.run(command + marker + args.split(" || ")[0], cwd=out, check=True)
            return script.is_file()
    return False


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("example", choices=EXAMPLES)
    parser.add_argument("folder", type=Path, help="New build directory or saved diagnostic folder")
    checks = parser.add_mutually_exclusive_group()
    checks.add_argument(
        "--check", action="store_true", help="Recheck an existing diagnostic build without rebuilding"
    )
    checks.add_argument(
        "--emulate", action="store_true", help="Check a saved diagnostic and exercise it in ESP-EMU"
    )
    options = parser.parse_args()
    folder = options.folder.resolve()
    project = folder / options.example
    manifest = folder / "baseline.json"
    if options.check or options.emulate:
        if options.emulate:
            if options.example == "03_wifi":
                parser.error("The scan requires a physical companion radio. Use --check for the files.")
            if not os.environ.get("ESP_EMU_DIR"):
                parser.error("Set ESP_EMU_DIR to the ESP-EMU directory")
        try:
            check_saved(project, manifest, emulate=options.emulate)
        except (OSError, KeyError, ValueError, yaml.YAMLError, FatalError) as error:
            parser.exit(1, f"Diagnostic rejected. {error}\n")
        except subprocess.CalledProcessError:
            parser.exit(1, f"ESP-EMU check failed for {project.name}. See the diagnostic output above.\n")
        return
    if not os.environ.get("IDF_PATH") or not os.environ.get("WAVESHARE_KNOB_DIR"):
        parser.error("Activate ESP-IDF and run third_party/setup.ps1 -Board first")
    idf = Path(os.environ["IDF_PATH"]) / "tools/idf.py"
    env = dict(os.environ, IDF_TARGET="esp32p4")
    if os.name == "nt":
        # The vendor examples can exceed CreateProcess's limit on include paths.
        env["CMAKE_NINJA_FORCE_RESPONSE_FILE"] = "ON"
    prepare(folder, options.example)
    for command in (["bmgr", "-b", BOARD], ["build"]):
        argv = [sys.executable, str(idf), *command]
        try:
            subprocess.run(argv, cwd=project, env=env, check=True)
        except subprocess.CalledProcessError:
            if os.name != "nt" or command != ["build"] or not retry_linker_script(project / "build"):
                raise
            subprocess.run(argv, cwd=project, env=env, check=True)
    record, _ = read_build(project)
    manifest.write_text(json.dumps(record, indent=2) + "\n", encoding="ascii")
    print("Build record:", manifest)
    print("Physical boot and recovery are unverified.")


if __name__ == "__main__":
    main()
