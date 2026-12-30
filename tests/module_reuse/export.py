"""Build a headless or LVGL consumer from its declared Rust dependencies alone."""

import argparse
import json
import shutil
import subprocess
import tomllib
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
RUST = ROOT / "rust"
PANEL = [
    "desktop/lv_conf.h",
    "third_party/cmake/archive.cmake",
    "third_party/cmake/lvgl.cmake",
    "third_party/versions.json",
    "rust/bridge/CMakeLists.txt",
    "rust/bridge/generate.py",
    "rust/bridge/graphics.c",
]


def copy(source, target):
    if source.is_symlink() or not source.is_file() or ".local." in source.name:
        raise ValueError(f"Expected a public file, got {source.name}")
    target.parent.mkdir(parents=True, exist_ok=True)
    if not target.exists() or source.read_bytes() != target.read_bytes():
        shutil.copyfile(source, target)


def copy_inputs(project, files):
    for name in files:
        copy(ROOT / name, project / name)


def dependencies(packages):
    """Follow only local package edges. Leave third-party crates to Cargo."""
    members = set()
    pending = [RUST / name for name in packages]
    while pending:
        package = pending.pop().resolve()
        name = package.relative_to(RUST).as_posix()
        if name in members:
            continue
        if not name.startswith("libs/") and name not in packages:
            raise ValueError(f"The exported library now depends on {name}")
        members.add(name)
        doc = tomllib.loads((package / "Cargo.toml").read_text(encoding="utf-8"))
        for dep in doc.get("dependencies", {}).values():
            if isinstance(dep, dict) and "path" in dep:
                pending.append(package / dep["path"])
    return sorted(members)


def stage(project, packages, extra=()):
    """Create a small Cargo workspace. It has no link to the original checkout."""
    if project.resolve().is_relative_to(ROOT):
        raise ValueError("Use a separate directory outside the checkout")
    members = dependencies(packages)
    for member in members:
        base = RUST / member
        for pattern in ("Cargo.toml", "build.rs", "src/**/*.rs", "examples/*.rs", "fixtures/**/*.xml"):
            for path in base.glob(pattern):
                name = path.relative_to(ROOT)
                copy(path, project / name)
    copy_inputs(project, ["rust/rust-toolchain.toml", "rust/Cargo.lock"])
    manifest = RUST / "Cargo.toml"
    profile = manifest.read_text(encoding="ascii").partition("[profile.dev]")[2]
    text = f'[workspace]\nmembers = {json.dumps(members + list(extra))}\nresolver = "3"\n'
    (project / "rust/Cargo.toml").write_text(text + "\n[profile.dev]" + profile, encoding="ascii")
    # Cargo prunes unrelated packages from the copied lock. Preserve the pinned
    # versions and forbid any registry traffic during this check.
    cargo(project, "metadata", "--format-version", "1", quiet=True)


def cargo(project, *args, quiet=False):
    subprocess.run(
        ["cargo", *args, "--offline"],
        cwd=project / "rust",
        stdout=subprocess.DEVNULL if quiet else None,
        check=True,
    )


def check(project, face):
    if face:
        copy_inputs(project, PANEL)
        stage(project, ["app/policy", "app/panel"])
        cargo(project, "run", "--locked", "-p", "puck-panel", "--features", "graphics", "--example", "press_release")
    else:
        stage(project, ["runtime", "hid"])
        cargo(project, "test", "--locked", "-p", "avr-control", "--lib")
        cargo(project, "test", "--locked", "-p", "media-clients", "-p", "hid-input", "--lib")
        cargo(project, "run", "--locked", "-p", "media-clients", "--example", "remote")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--face", action="store_true", help="Export the dial with its LVGL adapter")
    args = parser.parse_args()
    with TemporaryDirectory() as directory:
        check(Path(directory), args.face)


if __name__ == "__main__":
    main()
