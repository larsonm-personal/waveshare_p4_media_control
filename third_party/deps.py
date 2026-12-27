"""List, check and synchronize the project's direct dependency pins."""

import argparse
import json
import re
import sys
from pathlib import Path

from updates import check_updates, dependencies

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent

CLIENTS = {
    "android_tv": "androidtvremote2",
    "cast_status": "PyChromecast",
    "closet_ir": "aioesphomeapi",
    "ha_client": "aiohttp",
    "heos": "pyheos",
    "lg_webos": "aiowebostv",
    "panasonic_bluray": "panacotta",
}


def load_pins():
    pins = json.loads((HERE / "versions.json").read_text(encoding="ascii"))
    for name, source in pins["github"].items():
        if not re.fullmatch(r"[0-9a-f]{40}|v?\d+\.\d+(?:\.\d+)?", source["ref"]):
            raise ValueError(f"{name} needs an exact release or a full commit ID")
        if ("archive" in source or name == "esp_emu") and not re.fullmatch("[0-9a-f]{64}", source["sha256"]):
            raise ValueError(f"{name} needs an archive SHA-256")
    for group in ("python", "npm", "idf"):
        for name, value in pins[group].items():
            if not re.fullmatch(r"\d+(?:\.\d+)+(?:~\d+)?", value):
                raise ValueError(f"{name} needs an exact version, got {value!r}")
    return pins


def idf_versions(pins):
    github = pins["github"]
    idf = github["esp_idf"]["ref"].removeprefix("v")
    if idf.count(".") == 1:
        idf += ".0"
    return pins["idf"] | {"idf": idf, "lvgl/lvgl": github["lvgl"]["ref"].removeprefix("v")}


def web_packages(pins):
    # npm itself is used to bootstrap pnpm-only hosts.
    return {k: v for k, v in pins["npm"].items() if k != "npm"}


def manifests(pins):
    """Keep native manifests usable by pip, npm and IDF without running this tool at build time."""
    py = pins["python"]

    def requirements(*packages):
        return "".join(f"{name}=={py[name]}\n" for name in packages)

    for module, package in CLIENTS.items():
        yield f"modules/{module}/requirements.txt", requirements(package)
    yield (
        "desktop/room_pc/requirements.txt",
        (
            "-r ../../modules/lg_webos/requirements.txt\n"
            "-r ../../modules/android_tv/requirements.txt\n"
            "-r ../../modules/ha_client/requirements.txt\n" + requirements("zeroconf")
        ),
    )
    yield (
        "third_party/python/board.txt",
        requirements("esp-bmgr-assist", "fonttools", "esptool", "cryptography"),
    )

    components = idf_versions(pins)
    lvgl = components["lvgl/lvgl"]

    def exact(*names):
        return "".join(f'  {name}: "=={components[name]}"\n' for name in names)

    usb = ("espp/usb_device", "espressif/esp_tinyusb")
    yield (
        "hardware/main/idf_component.yml",
        "targets:\n  - esp32p4\ndependencies:\n"
        + exact("idf", "waveshare/waveshare_boards", "espressif/esp_board_manager"),
    )
    yield "hardware/main/remote_store/idf_component.yml", "dependencies:\n" + exact("espressif/zlib")
    yield "modules/ha_discovery/idf_component.yml", "dependencies:\n" + exact("espressif/mdns")
    yield "hardware/main/usb/puck_usb/idf_component.yml", "dependencies:\n" + exact(*usb)
    yield "tests/ota_probe/main/idf_component.yml", "dependencies:\n" + exact("espp/ota", *usb)
    yield (
        "modules/firmware_update/idf_component.yml",
        ("dependencies:\n" + exact("espressif/cjson", "espp/ota") + '  idf: ">=6.1"\n'),
    )
    yield "src/idf_component.yml", f'dependencies:\n  lvgl/lvgl:\n    version: "=={lvgl}"\n    public: true\n'

    web = {
        "name": "puck-web-lint",
        "private": True,
        "engines": {"node": "^22.22.0 || >=24.8.0"},
        "devDependencies": web_packages(pins),
    }
    yield "third_party/web/package.json", json.dumps(web, indent=2) + "\n"


def check_files(pins, *, write=False, root=ROOT):
    problems = []
    for path, body in manifests(pins):
        target = root / path
        header = "# Generated from third_party/versions.json by third_party/deps.py\n"
        text = header + body if target.suffix in {".txt", ".yml"} else body
        if target.exists() and target.read_text(encoding="utf-8") == text:
            continue
        if write:
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(text, encoding="ascii", newline="\n")
            print(f"Wrote {path}")
        else:
            problems.append(f"Stale {path}. Run python third_party/deps.py sync.")

    lock = json.loads((root / "third_party/web/package-lock.json").read_text(encoding="utf-8"))["packages"]
    expected = web_packages(pins)
    if lock[""]["devDependencies"] != expected or any(
        lock.get(f"node_modules/{name}", {}).get("version") != version for name, version in expected.items()
    ):
        problems.append("Refresh third_party/web/package-lock.json with third_party/setup.ps1 -WebLock.")

    # The tracked IDF 3.x lock describes the ordinary board. Alternate profiles
    # resolve additional components into their own ignored build folders.
    board = (root / "hardware/dependencies.lock").read_text(encoding="utf-8")
    locked = dict(re.findall(r"^  ([\w/-]+):\n(?:    .*\n)*?    version: (\S+)$", board, re.MULTILINE))
    expected = idf_versions(pins)
    problems.extend(
        f"Reconfigure the normal hardware build to lock {name} at {expected[name]}."
        for name in ("idf", "lvgl/lvgl", "espressif/esp_board_manager", "waveshare/waveshare_boards")
        if locked.get(name) != expected[name]
    )
    return problems


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["list", "check", "sync", "updates"], nargs="?", default="list")
    action = parser.parse_args().action
    pins = load_pins()
    if action == "list":
        for source, name, version in dependencies(pins):
            print(f"{source:10} {name:38} {version}")
        return 0
    if action == "updates":
        return check_updates(pins)
    issues = check_files(pins, write=action == "sync")
    if issues:
        print(*issues, sep="\n", file=sys.stderr)
        return 1
    print("Dependency manifests and direct lock entries agree with versions.json.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError) as error:
        sys.exit(f"Dependency check failed. {error}")
