"""Exercise the actual CMake/Cargo edge on a disposable host consuming image."""

import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
CMAKE = """cmake_minimum_required(VERSION 3.25)
project(incremental LANGUAGES CXX)
include(rust/controller.cmake)
add_library(probe STATIC probe.cpp)
puck_link_controller(probe "${python}" "host")
"""


def run(directory, cmake):
    rust = directory / "rust"
    shutil.copytree(ROOT / "rust", rust, ignore=shutil.ignore_patterns("target", "__pycache__"))
    (directory / "CMakeLists.txt").write_text(CMAKE, encoding="ascii")
    (directory / "probe.cpp").write_text('#include "puck_abi.h"\n', encoding="ascii")
    build = directory / "build"
    subprocess.run(
        [
            cmake,
            "-S",
            directory,
            "-B",
            build,
            f"-Dpython={Path(sys.executable).as_posix()}",
            "-DCMAKE_BUILD_TYPE=Release",
        ],
        check=True,
    )
    output = build / "controller/host/Release"
    stamp = output / "complete.stamp"
    report = output / "abi.json"

    def compile_image(before=None, *, fail=False):
        result = subprocess.run(
            [cmake, "--build", build, "--config", "Release", "--parallel", "3", "--target", "probe"],
            check=False,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
        )
        if (result.returncode != 0) != fail:
            raise RuntimeError(result.stdout.decode(errors="replace")[-2000:])
        if fail:
            return None
        updated = stamp.stat().st_mtime_ns
        if before and updated == before:
            raise RuntimeError("No build after a source or graph edit")
        return updated

    def reject(target="host"):
        files = json.loads(stamp.read_bytes())["sha256"]
        archive = next(name for name in files if name.endswith((".lib", ".a")))
        result = subprocess.run(
            [sys.executable, "-B", rust / "compile.py", "--check", output, archive, target],
            check=False,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
        )
        if result.returncode == 0 or b"RuntimeError" not in result.stdout:
            raise RuntimeError(f"Unexpected digest verdict {result.stdout[-500:]}")

    first = compile_image()
    original = report.read_bytes()
    published = {path: path.stat().st_mtime_ns for path in output.iterdir() if path.is_file()}
    if compile_image() != first or any(path.stat().st_mtime_ns != t for path, t in published.items()):
        raise RuntimeError("Unchanged build rewrote the controller")
    reject("other-architecture")
    header = output / "puck_abi.h"
    header.write_bytes(header.read_bytes() + b"\n// stale\n")
    reject()
    lock = rust / "Cargo.lock"
    lock.write_bytes(lock.read_bytes() + b"\n# incremental dependency probe\n")
    second = compile_image(first)
    schema = rust / "bindings/contract.py"
    source = schema.read_bytes()
    schema.write_bytes(source + b'\nRECORDS["PkFixture"] = ("native", "generation:id")\n')
    reject()
    third = compile_image(second)
    if b"PkFixture" not in header.read_bytes() or original == report.read_bytes():
        raise RuntimeError("Schema did not reach consumers")
    old = json.loads(report.read_bytes())
    old["lines"]["puck_obsolete.inc"] = 1
    report.write_text(json.dumps(old), encoding="ascii")
    obsolete = output / "puck_obsolete.inc"
    obsolete.write_bytes(b"obsolete\n")
    schema.write_bytes(source)
    fourth = compile_image(third)
    if original != report.read_bytes() or obsolete.exists():
        raise RuntimeError("Stale generated files after schema restoration")
    orphan = rust / "app/policy/src/unreferenced.rs"
    orphan.write_bytes(b"// Exercise module addition and removal.\n")
    fifth = compile_image(fourth)
    orphan.unlink()
    sixth = compile_image(fifth)
    module = rust / "app/policy/src/lib.rs"
    saved = module.read_bytes()
    module.write_bytes(saved + b'\ncompile_error!("interrupted");\n')
    compile_image(fail=True)
    if stamp.stat().st_mtime_ns != sixth:
        raise RuntimeError("Partial archive published after a failed compile")
    module.write_bytes(saved)
    compile_image()
    if original != report.read_bytes():
        raise RuntimeError("Unstable manifest")
    print("Clean, no-op, stale, target, lock, schema, prune, add, remove, failure and recovery passed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--cmake", default="cmake")
    with TemporaryDirectory() as temp:
        run(Path(temp), parser.parse_args().cmake)
