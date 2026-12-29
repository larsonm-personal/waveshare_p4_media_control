"""Stage and run a standalone ESP-IDF application with only the selected public clients."""

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
CLIENTS = {
    "lan": (
        "identity.cpp identity.h leaf.h proto.h stream.cpp stream.h trust.cpp trust.h "
        "websocket.cpp websocket.h tests/messages.h"
    ),
    "lg_webos": "webos.cpp webos.h",
    "android_tv": "android_tv.cpp android_tv.h pairing.cpp",
    "heos": "observer.cpp observer.h",
    "cast_status": "monitor.cpp monitor.h",
}


def copy(source, project, names):
    for name in names:
        file = source / name
        if file.is_symlink() or not file.is_file():
            raise ValueError(f"Missing public source {name}")
        dest = project / name
        dest.parent.mkdir(exist_ok=True, parents=True)
        if not dest.exists() or file.read_bytes() != dest.read_bytes():
            shutil.copyfile(file, dest)


def stage(project):
    if project.is_relative_to(ROOT):
        raise ValueError("Export to a separate directory outside the checkout")
    # Existing build files are safe to reuse only in this sample's directory.
    stamp = project / ".kiosk-project"
    if project.exists() and any(project.iterdir()) and not stamp.is_file():
        raise ValueError("Use an empty directory")
    project.mkdir(parents=True, exist_ok=True)
    stamp.touch()
    copy(
        HERE / "device", project, ["CMakeLists.txt", "defaults.txt", "main/CMakeLists.txt", "main/kiosk.cpp"]
    )
    for module, names in CLIENTS.items():
        copy(
            ROOT / "modules" / module,
            project / "components" / module,
            ["CMakeLists.txt", "README.md", *names.split()],
        )


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("project", type=Path)
    ap.add_argument("headers", type=Path, help="nlohmann/json include folder")
    ap.add_argument("--emu", type=Path, help="ESP-EMU distribution for the optional boot check")
    args = ap.parse_args()
    project = args.project.resolve()
    headers = args.headers.resolve(strict=True)
    if not (headers / "nlohmann/json.hpp").is_file():
        raise ValueError("Missing nlohmann/json.hpp")
    stage(project)
    sdk = Path(os.environ["IDF_PATH"])
    out = project / "build"
    subprocess.run(
        [sys.executable, sdk / "tools/idf.py", "-D", f"JSON_HEADERS={headers.as_posix()}", "build"],
        cwd=project,
        check=True,
    )
    if args.emu:
        image = out / "kiosk-merged.bin"
        subprocess.run(
            [sys.executable, "-m", "esptool", "--chip", "esp32p4", "merge-bin", "-o", image, "@flash_args"],
            cwd=out,
            check=True,
        )
        subprocess.run(
            ["node", HERE / "kiosk.mjs", args.emu.resolve(), image], cwd=project, check=True, timeout=75
        )


if __name__ == "__main__":
    main()
