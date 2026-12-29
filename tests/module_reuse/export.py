"""Build a headless consumer in a fresh directory with only the declared source inputs."""

import argparse
import shutil
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
MODULES = {
    "denon": ["src/*.cpp", "include/denon/*.h", "tests/sample.h", "tests/test.cpp"],
    "ha_observer": ["ha_observer.cpp", "ha_observer.h", "tests/observer_test.cpp"],
    "ui_volume": ["volume.cpp", "volume.h", "tests/volume_test.cpp"],
    "sequencer": ["sequence.cpp", "sequence.h", "switch_targets.h", "tests/sequence_test.cpp"],
    "hid_remote": ["*.cpp", "*.h", "tests/*.cpp", "tests/*.h", "hid_input/*", "examples/*.h"],
}


def stage(project):
    shutil.copyfile(Path(__file__).with_name("remote.cpp"), project / "remote.cpp")
    shutil.copyfile(Path(__file__).with_name("export.cmake"), project / "CMakeLists.txt")
    for name, names in MODULES.items():
        module = ROOT / "modules" / name
        for pattern in ["CMakeLists.txt", "README.md", *names]:
            for path in module.glob(pattern):
                if not path.is_file():
                    continue
                relative = path.relative_to(module)
                if (
                    path.is_symlink()
                    or ".local." in path.name
                    or path.suffix not in {".cpp", ".h", ".txt", ".md"}
                ):
                    raise ValueError(f"Unlisted module file {relative}")
                dest = project / name / relative
                dest.parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(path, dest)


def face_stage(project):
    shutil.copyfile(Path(__file__).with_name("face.cmake"), project / "CMakeLists.txt")
    shutil.copyfile(ROOT / "desktop/lv_conf.h", project / "lv_conf.h")
    inputs = [
        "src/*.h",
        "src/*.cpp",
        "src/*.cmake",
        "src/CMakeLists.txt",
        "src/ui/*.h",
        "src/ui/*.cpp",
        "src/ui/*.in",
        "src/tests/press_release.cpp",
        "src/defaults/pages/settings.json",
        "rust/*.toml",
        "rust/Cargo.lock",
        "rust/*.cmake",
        "rust/compile.py",
        "rust/bindings/*.in",
        "rust/bindings/*.py",
        "rust/bindings/documents.json",
    ]
    for folder in ("rust/app", "rust/libs"):
        inputs.extend([folder + "/**/*.rs", folder + "/**/Cargo.toml"])
    for pattern in inputs:
        for path in ROOT.glob(pattern):
            relative = path.relative_to(ROOT)
            if "target" in relative.parts or "build" in relative.parts or not path.is_file():
                continue
            if path.is_symlink() or ".local." in path.name:
                raise ValueError(f"Unexpected file {relative}")
            dest = project / relative
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, dest)


def run(project, native, parser, face=False):
    def command(*args):
        subprocess.run(args, check=True, cwd=project)

    entries = {}
    for line in (native / "CMakeCache.txt").read_text(encoding="utf-8").splitlines():
        if "=" in line and not line.startswith(("/", "#")):
            key, value = line.split("=", 1)
            entries[key.split(":")[0]] = value

    def dependency(key, directory):
        override = entries.get(f"FETCHCONTENT_SOURCE_DIR_{key}")
        return Path(override) if override else native / "_deps" / (directory + "-src")

    cmake = Path(entries["CMAKE_COMMAND"])
    ctest = cmake.with_name("ctest" + cmake.suffix)
    generator = ["-G", entries["CMAKE_GENERATOR"]]
    if platform := entries.get("CMAKE_GENERATOR_PLATFORM"):
        generator.extend(["-A", platform])
    dependencies = {
        "JSON": dependency("JSON", "json"),
        "TINYXML2": dependency("TINYXML2", "tinyxml2"),
        "PARSER": parser or dependency("HID_REPORT_PARSER", "hid_report_parser"),
    }
    if face:
        generated = native / "_deps/lvgl-build"
        libs = [
            p
            for p in generated.rglob("*")
            if p.name in ("liblvgl.a", "lvgl.lib") and ("Release" in p.parts or not platform)
        ]
        if len(libs) != 1:
            raise ValueError("Build the native Release target for LVGL first")
        dependencies = {"LVGL": dependency("LVGL", "lvgl"), "GENERATED": generated, "LIBRARY": libs[0]}
    paths = [f"-DEXTERNAL_{key}={path.resolve(strict=True).as_posix()}" for key, path in dependencies.items()]
    # A caller that only emits validated commands needs neither an XML parser
    # nor the Windows transport. Build before providing any dependency paths.
    if not face:
        command(cmake, "-S", "denon", "-B", "controls", *generator, "-DDENON_CONTROLS_ONLY=ON")
        command(cmake, "--build", "controls", "--config", "Release", "--target", "denon")
    command(cmake, "-S", ".", "-B", "out", *generator, *paths, "-DCMAKE_BUILD_TYPE=Release")
    command(cmake, "--build", "out", "--config", "Release", "--parallel", "3")
    command(ctest, "--test-dir", "out", "-C", "Release", "--no-tests=error", "--output-on-failure")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--build", type=Path, default=ROOT / "build")
    ap.add_argument("--parser", type=Path)
    ap.add_argument("--face", action="store_true", help="Export the Rust and LVGL face alone")
    args = ap.parse_args()
    with TemporaryDirectory() as directory:
        project = Path(directory)
        if project.resolve().is_relative_to(ROOT):
            raise ValueError("Use a temporary directory outside the source tree")
        (face_stage if args.face else stage)(project)
        run(project, args.build.resolve(), args.parser, args.face)


if __name__ == "__main__":
    main()
