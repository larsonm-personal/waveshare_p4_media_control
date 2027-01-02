"""Build the Windows x64 offline room from named release inputs only."""

import argparse
import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile

from .tests.standalone import inspect_image

ROOT = Path(__file__).resolve().parents[2]
IMAGE = "hardware/build-live/board-merged.bin"
NODE = "node-v22.22.0-win-x64"
SHA256 = "c97fa376d2becdc8863fcd3ca2dd9a83a9f3468ee7ccf7a6d076ec66a645c77a"
# Never walk a developer checkout, build directory, profile or arbitrary npm tree.
FILES = {
    "desktop/firmware/host": """
        board.mjs controls.mjs disk.mjs equipment.css equipment.js equipment.mjs
        evening.mjs tour.mjs flash.ps1 identities.ps1 interruption.mjs isolated.mjs
        lan.mjs machine.mjs main.mjs mdns.mjs panel.css panel.html panel.js panel.mjs
        rehearsal.mjs script.mjs sessions.js sessions.mjs usb.js usb.mjs virtual.mjs
        watch.mjs wiring.mjs""",
    "desktop/firmware/emulator": """
        board.mjs datagram.mjs guest.mjs network.mjs open.mjs recovery.mjs resolver.mjs storage.mjs""",
    "desktop/firmware/shared": "boot.mjs panel_pixels.js screen.js shell.css",
    "tests/standalone": """
        assistant.mjs board.mjs body.mjs cast.mjs check_evening.mjs heos.mjs
        receiver.mjs shield.mjs tv.mjs virtual_client.mjs""",
    "rust/clients/denon/fixtures": "info.xml labels.xml sources.xml",
    "third_party/web": "network.mjs",
}
EMU = """
    pkg/esp_emu.js pkg/esp_emu_bg.wasm pkg/LICENSE pkg/package.json
    vendor/esp_cosim_pb.js cosim.js"""
PACKAGES = {
    "ws": "LICENSE index.js wrapper.mjs lib/*.js",
    "tcpip": "LICENSE tcpip.wasm dist/*.js",
    "@tcpip/dns": "LICENSE dist/index.js",
    "@tcpip/wire": "LICENSE dist/index.js",
    "@tcpip/transport": "LICENSE dist/index.js",
    "@bjorn3/browser_wasi_shim": "LICENSE-APACHE LICENSE-MIT dist/*.js",
}


def include(archive, base, path, name):
    if not path.resolve(strict=True).is_relative_to(base.resolve()) or path.is_symlink():
        raise ValueError(f"Unexpected package input {path}")
    archive.write(path, name)


def dependencies(archive, modules):
    lock = json.loads((ROOT / "third_party/web/package-lock.json").read_bytes())["packages"]
    for package, patterns in PACKAGES.items():
        folder = modules / package
        data = json.loads((folder / "package.json").read_bytes())
        key = "node_modules/" + package
        if data["name"] != package or data["version"] != lock[key]["version"]:
            raise ValueError(f"Install the pinned version of {package}")
        for pattern in ["package.json", *patterns.split()]:
            files = sorted(folder.glob(pattern))
            if not files:
                raise ValueError(f"Missing {package}/{pattern}")
            for path in files:
                if ".local." in path.name or path.name.startswith("."):
                    raise ValueError(f"Unexpected runtime file {path}")
                name = path.relative_to(modules).as_posix()
                include(archive, modules, path, "third_party/web/node_modules/" + name)


def launcher(command):
    return rf"""@echo off
setlocal
cd /d "%~dp0" || exit /b 1
set "NODE_OPTIONS="
set "NODE_PATH="
set "PATH=%SystemRoot%\System32;%SystemRoot%"
"runtime\node.exe" --no-global-search-paths {command}
set "result=%errorlevel%"
if /i not "%~1"=="--batch" pause
exit /b %result%
""".replace("\n", "\r\n")


def build(args):
    if hashlib.sha256(args.node.read_bytes()).hexdigest() != SHA256:
        raise ValueError(f"Expected the official {NODE}.zip")
    inspect_image(args.firmware, "live")
    www = args.emulator / "www"
    if json.loads((www / "pkg/package.json").read_bytes())["version"] != "1.5.0":
        raise ValueError("Expected ESP-EMU 1.5.0")
    if args.output.suffix.lower() != ".zip":
        raise ValueError("Choose a .zip output")
    with TemporaryDirectory(dir=args.output.parent) as folder:
        output = Path(folder) / "room.zip"
        with ZipFile(output, "w", compression=ZIP_DEFLATED) as archive:
            with ZipFile(args.node) as node:
                for name in ("node.exe", "LICENSE"):
                    archive.writestr("runtime/" + name, node.read(NODE + "/" + name))
            for directory, files in FILES.items():
                for file in files.split():
                    name = directory + "/" + file
                    include(archive, ROOT, ROOT / name, name)
            for file in EMU.split():
                include(archive, www, www / file, "runtime/esp-emu/www/" + file)
            archive.writestr("runtime/esp-emu/www/package.json", '{"type":"module"}')
            dependencies(archive, args.modules)
            archive.write(args.firmware, IMAGE)
            archive.writestr(
                "Start Virtual Room.cmd",
                launcher("desktop/firmware/host/main.mjs --offline-room --open"),
            )
            archive.writestr(
                "Check Evening.cmd",
                launcher(f"tests/standalone/check_evening.mjs runtime/esp-emu {IMAGE}"),
            )
            archive.write(ROOT / "desktop/firmware/evening.txt", "Read me.txt")
        output.replace(args.output)
    print(f"Built {args.output}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--node", type=Path, required=True, help=f"Official {NODE}.zip")
    parser.add_argument("--emulator", type=Path, required=True, help="ESP-EMU 1.5.0 WASM folder")
    parser.add_argument("--firmware", type=Path, default=ROOT / IMAGE)
    parser.add_argument("--modules", type=Path, default=ROOT / "third_party/web/node_modules")
    parser.add_argument("output", type=Path)
    build(parser.parse_args())


if __name__ == "__main__":
    main()
