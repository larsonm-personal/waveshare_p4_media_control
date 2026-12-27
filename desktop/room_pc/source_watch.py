"""Watch first-party room sources. Never treat the editable USB drive as code."""

import json
import os
import subprocess
from pathlib import Path

from .paths import ROOT

RUNTIME = ROOT / "build/desktop/room_pc"
LOG = RUNTIME / "reload.log"
IMAGE = "hardware/build-live/board-merged.bin"
COMPILED = {".c", ".cpp", ".cc", ".h", ".hpp", ".in", ".cmake"}
IGNORE = {
    "tests",
    "test",
    "__pycache__",
    "node_modules",
    "managed_components",
    "components",
    "build",
    "release",
}


def sources(root=ROOT):
    """File metadata is enough to coalesce editor saves, renames and deletes."""
    files = {}
    for top in ("src", "adapters", "modules", "desktop", "hardware", "third_party/cmake"):
        for parent, dirs, names in os.walk(root / top):
            dirs[:] = [d for d in dirs if d not in IGNORE and not d.startswith((".", "build-"))]
            for name in names:
                if name.startswith(".") or ".local." in name:
                    continue
                path = Path(parent) / name
                if (
                    name == "CMakeLists.txt"
                    or path.suffix
                    in COMPILED | {".py", ".js", ".mjs", ".html", ".css", ".ps1", ".svg", ".jsonc"}
                    or (top == "src" and path.suffix == ".json")
                    or name.endswith(".template.json")
                ):
                    files[path.relative_to(root).as_posix()] = path
    for name in (
        "CMakeLists.txt",
        "hardware/partitions.csv",
        "hardware/sdkconfig.live",
        "hardware/sdkconfig.defaults",
        "hardware/main/idf_component.yml",
        IMAGE,
    ):
        files[name] = root / name
    snapshot = {}
    for name, path in files.items():
        try:
            stat = path.stat()
            snapshot[name] = (stat.st_mtime_ns, stat.st_size)
        except FileNotFoundError:
            continue
    return snapshot


class Changes:
    """Wait for two matching polls. Keep edits made while a build was running."""

    def __init__(self, snapshot):
        self.accepted = self.last = snapshot
        self.failed = None

    def ready(self, snapshot):
        stable = self.last == snapshot
        self.last = snapshot
        if not stable or snapshot in (self.accepted, self.failed):
            return set()
        return {
            name
            for name in snapshot.keys() | self.accepted.keys()
            if self.accepted.get(name) != snapshot.get(name)
        }

    def accept(self, snapshot):
        self.accepted = snapshot
        self.failed = None


def targets(changed):
    """Choose only the build steps needed by the running room."""
    work = set()
    for name in changed:
        if name == IMAGE:
            work.add("restart")
        elif name.startswith("hardware/"):
            work.add("p4")
        elif (
            Path(name).suffix in COMPILED
            or name.endswith("CMakeLists.txt")
            or name.startswith("src/defaults/")
        ):
            if not name.startswith("desktop/"):
                work.add("p4")
            if not name.startswith("modules/live_room/"):
                work.add("native")
        elif name.endswith((".js", ".html", ".css")):
            work.add("web")
        else:
            work.add("restart")
    return work


def build(work):
    """Use the existing builders and only the SDK paths from the last live build."""
    if not work & {"p4", "native"}:
        return
    with LOG.open("w", encoding="utf-8") as log:

        def run(args, env=None):
            subprocess.run(
                args,
                cwd=ROOT,
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=log,
                stderr=subprocess.STDOUT,
                check=True,
                creationflags=subprocess.CREATE_NO_WINDOW,
            )

        if "native" in work:
            cache = (ROOT / "build/CMakeCache.txt").read_text(encoding="utf-8")
            cmake = next(
                line.split("=", 1)[1] for line in cache.splitlines() if line.startswith("CMAKE_COMMAND:")
            )
            run(
                [
                    cmake,
                    "--build",
                    "build",
                    "--config",
                    "Release",
                    "--target",
                    "puck_usb",
                    "puck_receiver",
                    "--parallel",
                    "3",
                ]
            )
        if "p4" in work:
            tools = json.loads((RUNTIME / "rebuild.local.json").read_bytes())
            env = {**os.environ, **tools["sdk"], "PYTHONUTF8": "1", "PYTHONDONTWRITEBYTECODE": "1"}
            env["PATH"] = os.pathsep.join([*tools["directories"], env["PATH"]])
            run(
                [
                    tools["shell"],
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    ROOT / "desktop/firmware/build.ps1",
                    "-LiveRoom",
                ],
                env,
            )
