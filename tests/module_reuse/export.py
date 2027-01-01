"""Build a headless or LVGL consumer from its declared Rust dependencies alone."""

import argparse
import json
import os
import shutil
import subprocess
import tomllib
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
RUST = ROOT / "rust"
APPS = ("zone", "progress", "booth")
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
        if not name.startswith("libs/") and name != "clients/transport" and name not in packages:
            raise ValueError(f"The exported library now depends on {name}")
        members.add(name)
        doc = tomllib.loads((package / "Cargo.toml").read_text(encoding="utf-8"))
        pending.extend(
            package / dep["path"]
            for section in ("dependencies", "dev-dependencies")
            for dep in doc.get(section, {}).values()
            if isinstance(dep, dict) and "path" in dep
        )
    return sorted(members)


def copy_packages(project, packages):
    """Copy a local dependency tree without the application or a parent workspace."""
    if project.resolve().is_relative_to(ROOT):
        raise ValueError("Use a separate directory outside the checkout")
    members = dependencies(packages)
    for member in members:
        base = RUST / member
        for pattern in (
            "Cargo.toml",
            "build.rs",
            "build_support/*.rs",
            "src/**/*.rs",
            "examples/*.rs",
            "fixtures/**/*.xml",
        ):
            for path in base.glob(pattern):
                name = path.relative_to(ROOT)
                copy(path, project / name)
    copy_inputs(project, ["rust/rust-toolchain.toml"])
    return members


def stage(project, packages, extra=()):
    """Create a small Cargo workspace. It has no link to the original checkout."""
    members = copy_packages(project, packages)
    copy_inputs(project, ["rust/Cargo.lock"])
    manifest = RUST / "Cargo.toml"
    profile = manifest.read_text(encoding="ascii").partition("[profile.dev]")[2]
    text = f'[workspace]\nmembers = {json.dumps(members + list(extra))}\nresolver = "3"\n'
    (project / "rust/Cargo.toml").write_text(text + "\n[profile.dev]" + profile, encoding="ascii")
    # Cargo prunes unrelated packages from the copied lock. Preserve the pinned
    # versions and forbid any registry traffic during this check.
    cargo(project, "metadata", "--format-version", "1", quiet=True)


def cargo(project, *args, quiet=False):
    subprocess.run(
        ["cargo", "--offline", *args],
        cwd=project / "rust",
        stdout=subprocess.DEVNULL if quiet else None,
        check=True,
    )


def defaults(project):
    for source in (ROOT / "src/defaults").rglob("*.json"):
        copy(source, project / source.relative_to(ROOT))


def check_services(project):
    """Run device logic with the directory, flash and transport fixtures."""
    defaults(project)
    copy_inputs(
        project,
        [
            "modules/ha_enrollment/home_assistant_token_entry.template.json",
            "modules/wifi_settings/wifi_password_entry.template.json",
        ],
    )
    profiles = ROOT / "modules/image_remote/profiles"
    for config in profiles.glob("*/profile.jsonc"):
        for item in (config, config.with_name("face.svg")):
            copy(item, project / item.relative_to(ROOT))
    services = ("profiles", "equipment", "storage", "update", "webmin")
    for service in services:
        for test in (RUST / "app" / service / "tests").rglob("*.rs"):
            copy(test, project / test.relative_to(ROOT))
    stage(
        project,
        [
            *(f"app/{name}" for name in services),
            "app/config",
            "app/room",
            "app/policy",
            "app/dial",
            "clients/denon",
            "clients/assistant",
            "clients/players",
            "hid",
        ],
    )
    for name in ("controller", "panel", "product", "sim"):
        if (project / "rust/app" / name).exists():
            raise ValueError(f"Service tests unexpectedly need {name}")
    selection = []
    for service in services:
        selection.extend(["-p", f"puck-{service}"])
    cargo(project, "test", "--locked", *selection)
    cargo(project, "test", "--locked", "-p", "puck-profiles", "--features", "hid")
    cargo(project, "test", "--locked", "-p", "puck-policy", "--lib", "--", "network::", "approval::")


def check_desktop(project):
    """Build offline commands and desktop without the live controller or firmware."""
    copy_inputs(
        project,
        [
            *PANEL,
            "config.example.json",
            "denon.example.jsonl",
            "display.example.json",
            "ir-buttons.example.json",
            "docs/examples/shield-keypad.json",
            "docs/examples/shield-presets.json",
            "docs/examples/switch-scenes.proposal.json",
        ],
    )
    defaults(project)
    stage(
        project,
        [
            "app/config",
            "app/dial",
            "app/policy",
            "app/room",
            "app/sim",
            "app/panel",
            "app/monitor",
            "desktop",
            "tools",
            "hid",
            "clients/denon",
            "clients/disc",
            "clients/assistant",
        ],
    )
    for name in ("product", "controller", "equipment"):
        if (project / "rust/app" / name).exists():
            raise ValueError(f"The desktop export must omit {name}")
    for test in (RUST / "tools/tests/dial").glob("*.rs"):
        copy(test, project / test.relative_to(ROOT))
    cargo(project, "build", "--locked", "-p", "puck-tools", "--bins")
    cargo(project, "test", "--locked", "-p", "puck-tools", "--test", "dial")
    cargo(project, "test", "--locked", "-p", "puck-monitor", "--lib")
    cargo(project, "run", "--locked", "-p", "puck-monitor", "--example", "observer")
    cargo(project, "test", "--locked", "-p", "puck-desktop", "--lib")
    cargo(project, "run", "--locked", "-p", "puck-sim", "--example", "scene")
    cargo(project, "run", "--locked", "-p", "puck-desktop", "--features", "graphics", "--bin", "puck_tests")


def check(project, face):
    if face:
        copy_inputs(project, PANEL)
        copy_inputs(project, ["rust/app/panel/tests/picture.rs", "rust/app/panel/tests/touch.rs"])
        copy_inputs(project, ["rust/app/dial/tests/face.rs"])
        stage(project, ["app/dial", "app/panel"])
        if (project / "rust/app/policy").exists():
            raise ValueError("The dial export must work without application policy")
        cargo(project, "test", "--locked", "-p", "puck-dial", "--tests")
        cargo(project, "test", "--locked", "-p", "puck-panel", "--tests")
        cargo(project, "run", "--locked", "-p", "puck-panel", "--example", "input")
        cargo(
            project,
            "run",
            "--locked",
            "-p",
            "puck-panel",
            "--features",
            "graphics",
            "--example",
            "press_release",
        )
    else:
        check_clients(project)
        check_apps(project, APPS)


def check_clients(project):
    """Each example gets its own checkout and only its declared dependencies."""
    cases = [
        ("clients/denon", "remote"),
        ("clients/assistant", "switch"),
        ("clients/players", None),
        ("clients/disc", None),
        ("hid", "gatt_press"),
    ]
    for package, example in cases:
        consumer = project / package
        examples = []
        if package == "clients/players":
            # Exercise the kiosk against the host transport too. API changes
            # should break this check even on machines without ESP-IDF.
            source = ROOT / "tests/module_reuse/device/rust/kiosk"
            for path in ("Cargo.toml", "src/lib.rs"):
                copy(source / path, consumer / "rust/kiosk" / path)
            examples.append("kiosk")
        stage(consumer, [package], examples)
        cargo(consumer, "test", "--locked", "--workspace", "--lib")
        if example:
            cargo(consumer, "run", "--locked", "--example", example)


def check_apps(project, names):
    """Each application is its own Cargo root, with no puck workspace or product sources."""
    for name in names:
        location = Path("tests/module_reuse/apps") / name
        source = ROOT / location
        manifest = tomllib.loads((source / "Cargo.toml").read_text(encoding="ascii"))
        packages = []
        for dep in manifest["dependencies"].values():
            package = (source / dep["path"]).resolve().relative_to(RUST).as_posix()
            if not package.startswith(("libs/", "clients/")):
                raise ValueError(f"{name} uses a product package: {package}")
            packages.append(package)

        checkout = project / name
        copy_packages(checkout, packages)
        app = checkout / location
        copy_inputs(checkout, [location / "Cargo.toml", location / "src/main.rs"])
        copy(RUST / "Cargo.lock", app / "Cargo.lock")
        args = ("--manifest-path", str(app / "Cargo.toml"))
        cargo(checkout, "metadata", "--format-version", "1", *args, quiet=True)
        cargo(checkout, "run", "--locked", *args)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--app", choices=APPS, help="Run one independent application")
    mode.add_argument("--face", action="store_true", help="Export the dial with its LVGL adapter")
    mode.add_argument(
        "--services", action="store_true", help="Run device tests without the SDK, desktop or LVGL"
    )
    mode.add_argument("--desktop", action="store_true", help="Build and run the desktop without the firmware")
    args = parser.parse_args()
    # Use a caller-provided short build root on Windows. MSBuild's file
    # tracker still has a path limit in deeply nested CMake projects.
    build_root = os.environ.get("CARGO_TARGET_DIR")
    if build_root:
        Path(build_root).mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as directory, TemporaryDirectory(dir=build_root) as target:
        # Cargo build scripts keep CMake caches with the exact original
        # source path. Each detached project has a new path.
        os.environ["CARGO_TARGET_DIR"] = str(Path(target).resolve())
        if args.app:
            check_apps(Path(directory), [args.app])
        elif args.services:
            check_services(Path(directory))
        elif args.desktop:
            check_desktop(Path(directory))
        else:
            check(Path(directory), args.face)


if __name__ == "__main__":
    main()
