"""Drive the pinned Cargo build. Keep a single matched header/archive pair per image."""

import hashlib
import json
import os
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent
COPIED = (
    "puck_abi.h",
    "puck_switches.inc",
    "puck_controls.inc",
    "puck_actions.inc",
    "puck_content.inc",
    "puck_style.inc",
    "puck_goals.inc",
    "puck_files.inc",
    "puck_keyboard.inc",
    "puck_transport.hpp",
    "puck_documents.hpp",
    "puck_session.hpp",
    "puck_avr.inc",
    "puck_scene.inc",
    "puck_paint.inc",
    "puck_pages.inc",
    "puck_menu.inc",
    "puck_shortcut.inc",
    "abi.json",
)


def materialize(path, content):
    if not path.is_file() or path.read_bytes() != content:
        staging = path.with_suffix(path.suffix + ".tmp")
        staging.write_bytes(content)
        staging.replace(path)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def inputs():
    # Also detect a graph change missed by the enclosing build tool. Include
    # names as well as contents so an empty, removed module still invalidates.
    result = hashlib.sha256()
    paths = [ROOT / name for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "compile.py")]
    for folder in ("app", "libs", "bindings"):
        paths.extend(
            path
            for path in (ROOT / folder).rglob("*")
            if path.is_file() and (path.suffix in {".rs", ".py", ".in", ".json"} or path.name == "Cargo.toml")
        )
    for path in sorted(paths):
        result.update(path.relative_to(ROOT).as_posix().encode("utf-8") + b"\0")
        result.update(digest(path).encode("ascii"))
    return result.hexdigest()


def check(directory, archive, target):
    stamp = json.loads((directory / "complete.stamp").read_bytes())
    if stamp["target"] != target:
        raise RuntimeError("Mixed controller targets")
    if stamp.get("inputs") != inputs():
        raise RuntimeError("Stale controller inputs. Rebuild from source.")
    for filename in (*COPIED, archive):
        if digest(directory / filename) != stamp["sha256"][filename]:
            raise RuntimeError(f"Modified controller output {filename}. Rebuild from source.")


def build(directory, archive, target):
    directory.mkdir(parents=True, exist_ok=True)
    before = inputs()
    pin = tomllib.loads((ROOT / "rust-toolchain.toml").read_text(encoding="ascii"))["toolchain"]
    env = {
        **os.environ,
        "RUSTUP_TOOLCHAIN": pin["channel"],
        "PUCK_PYTHON": sys.executable,
        "CARGO_TARGET_DIR": str(directory / "cargo"),
    }
    command = [
        "cargo",
        "build",
        "-p",
        "puck-ffi",
        "--locked",
        "--offline",
        "--release",
        "--message-format=json-render-diagnostics",
    ]
    if target.startswith("display-"):
        command += ["--no-default-features"]
    cpu = target.removeprefix("display-")
    if cpu != "host":
        command += ["--target", cpu]
    result = subprocess.run(command, env=env, cwd=ROOT, check=True, stdout=subprocess.PIPE)
    generated, library = None, None
    for line in result.stdout.splitlines():
        entry = json.loads(line)
        if entry["reason"] == "build-script-executed" and "puck-ffi" in entry["package_id"]:
            generated = Path(entry["out_dir"])
        if entry["reason"] == "compiler-artifact" and entry["target"]["name"] == "puck_ffi":
            for filename in entry["filenames"]:
                if filename.endswith((".lib", ".a")):
                    library = Path(filename)
    if not library or not generated:
        raise RuntimeError("Missing Rust controller library or bindings")
    if inputs() != before:
        raise RuntimeError("Controller sources changed during compilation")
    old_table = directory / "abi.json"
    if old_table.exists():
        old = json.loads(old_table.read_bytes())
        for name in old.get("lines", {}).keys() - set(COPIED):
            if name.startswith("puck_") and Path(name).name == name and name.endswith((".inc", ".h", ".hpp")):
                (directory / name).unlink(missing_ok=True)
    for name in COPIED:
        materialize(directory / name, (generated / name).read_bytes())
    materialize(directory / archive, library.read_bytes())
    stamp = {
        "target": target,
        "inputs": before,
        "sha256": {name: digest(directory / name) for name in (*COPIED, archive)},
    }
    materialize(directory / "complete.stamp", json.dumps(stamp, indent=2).encode("ascii"))


if __name__ == "__main__":
    run = check if sys.argv[1] == "--check" else build
    run(Path(sys.argv[-3]).resolve(), *sys.argv[-2:])
