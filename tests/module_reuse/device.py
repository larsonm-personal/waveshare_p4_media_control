"""Stage and run a standalone ESP-IDF application with only the selected public clients."""

import argparse
import os
import subprocess
import sys
from pathlib import Path

import export

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]

SAMPLE = [
    "CMakeLists.txt",
    "defaults.txt",
    "main/CMakeLists.txt",
    "rust/kiosk/Cargo.toml",
    "rust/kiosk/src/lib.rs",
]
BRIDGE = [
    "rust/bridge/cargo.cmake",
    "rust/bridge/identity.c",
    "rust/bridge/generate.py",
    "rust/bridge/http.c",
    "third_party/versions.json",
    "src/build_info.cmake",
]


def stage(project):
    if project.is_relative_to(ROOT):
        raise ValueError("Export to a separate directory outside the checkout")
    # Existing build files are safe to reuse only in this sample's directory.
    stamp = project / ".kiosk-project"
    if project.exists() and any(project.iterdir()) and not stamp.is_file():
        raise ValueError("Use an empty directory")
    project.mkdir(parents=True, exist_ok=True)
    stamp.touch()
    for name in SAMPLE:
        export.copy(HERE / "device" / name, project / name)
    export.copy_inputs(project, BRIDGE)
    export.stage(project, ["runtime"], ["kiosk"])


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("project", type=Path)
    ap.add_argument("--emu", type=Path, help="ESP-EMU distribution for the optional boot check")
    args = ap.parse_args()
    project = args.project.resolve()
    stage(project)
    sdk = Path(os.environ["IDF_PATH"])
    out = project / "build"
    subprocess.run(
        [sys.executable, sdk / "tools/idf.py", "build"],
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
            ["node", HERE / "boot.mjs", args.emu.resolve(), image, "Kiosk clients passed"],
            cwd=project,
            check=True,
            timeout=75,
        )


if __name__ == "__main__":
    main()
