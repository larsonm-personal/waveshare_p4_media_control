"""Check the private Rust graph and exercise each leaf as an unrelated consumer."""

import json
import os
import re
import shutil
import subprocess
import tarfile
import tomllib
from pathlib import Path
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
TARGET = "riscv32imafc-unknown-none-elf"
LEAVES = {
    "home-observer",
    "avr-control",
    "media-keys",
    "player-wire",
    "confirmed-volume",
    "bounded-json",
    "touch-regions",
    "guarded-sequence",
}
ALLOWED = {
    "probes": {"hid-input", "media-clients", "puck-panel", "puck-policy"},
    "desktop": {"puck-product", "puck-policy", "media-clients", "hid-input", "ir-picker"},
    "checks": {"puck-product", "puck-policy", "media-clients", "hid-input"},
    "libs/ir-picker": set(),
    "app/panel": {"puck-policy"},
    "hid": {"media-keys"},
    "app/product": {
        "puck-panel",
        "hid-input",
        "media-clients",
        "puck-policy",
        "avr-control",
        "media-keys",
        "guarded-sequence",
        "touch-regions",
        "bounded-json",
        "confirmed-volume",
    },
    "app/policy": {"media-keys", "confirmed-volume", "bounded-json", "touch-regions", "guarded-sequence"},
    "runtime": {"avr-control", "bounded-json", "home-observer", "player-wire"},
    **{f"libs/{name}": set() for name in LEAVES},
}


EXTERNAL = {
    "app/policy": {"itoa", "serde"},
    "app/product": {"serde", "serde_json", "base64", "zeroize", "roxmltree", "flate2", "crc32fast", "subtle"},
    "checks": {"serde_json"},
    "desktop": {"serde", "serde_json", "time"},
    "libs/ir-picker": {"cxx"},
    "hid": {"hidparser"},
    "runtime": {"serde", "serde_json", "zeroize", "roxmltree"},
}
BUILD = {
    "libs/ir-picker": {"cxx-build"},
    "app/product": {"puck-policy", "serde", "flate2", "sha2", "serde_json"},
}
PLATFORM = {
    "desktop": {"cfg(windows)": {"windows-sys"}},
    "app/product": {'cfg(not(target_os = "espidf"))': {"sha2"}},
    "runtime": {"cfg(windows)": {"windows-sys"}},
}


def manifest(folder):
    return tomllib.loads((folder / "Cargo.toml").read_text(encoding="ascii"))


def registry(spec):
    if isinstance(spec, str):
        return bool(spec)
    return (
        isinstance(spec, dict)
        and bool(spec.get("version"))
        and not (set(spec) - {"version", "features", "default-features", "optional"})
    )


def check(folder, key):
    doc = manifest(folder)
    package = doc["package"]
    if package.get("publish") is not False:
        raise ValueError(f"{key} must be private")
    sections = {"dependencies", "package", "lib", "features"}
    if key in ("probes", "desktop", "checks", "hid", "libs/ir-picker", "app/product"):
        sections.add("bin")
    if key == "app/panel":
        sections.add("example")
    if key in BUILD:
        sections.add("build-dependencies")
        for name, spec in doc.get("build-dependencies", {}).items():
            if name not in BUILD[key]:
                raise ValueError(f"{key} unexpected build dependency {name}")
            if name == "puck-policy":
                if spec != {"path": "../policy"}:
                    raise ValueError(f"{key} must build against the local policy")
            elif not registry(spec):
                raise ValueError(f"{key} invalid build dependency {name}")
    if key in PLATFORM:
        sections.add("target")
    if extra := doc.keys() - sections:
        raise ValueError(f"{key} unexpected manifest sections {extra}")
    deps = doc.get("dependencies", {})
    for target, configuration in doc.get("target", {}).items():
        if target not in PLATFORM[key] or set(configuration) != {"dependencies"}:
            raise ValueError(f"Unexpected platform section in {key}")
        for name, spec in configuration["dependencies"].items():
            # The switch inspection CLI exports the shared plan on the host.
            # Require the same local path as the device and only its serializer.
            if key == "app/product" and name == "puck-policy":
                if spec != {"path": "../policy", "features": ["serde"]}:
                    raise ValueError("Unexpected host policy dependency")
                continue
            if name not in PLATFORM[key][target] or not registry(spec):
                raise ValueError(f"Invalid dependency for {key} on {target}: {name}")
    if key == "app/policy" and "serde" in deps:
        if not isinstance(deps["serde"], dict) or deps["serde"].get("optional") is not True:
            raise ValueError("Switch plan serialization must stay optional")
    external = EXTERNAL.get(key, set())
    if extra := deps.keys() - ALLOWED[key] - external:
        raise ValueError(f"{key} unexpected dependencies {extra}")
    for name, dep in deps.items():
        if name in external:
            if not registry(dep):
                raise ValueError(f"{key} invalid registry dependency {name}")
            continue
        if not isinstance(dep, dict) or "path" not in dep or set(dep) - {"path", "features", "optional"}:
            raise ValueError(f"{key} requires a local explicit dependency for {name}")
        dest = (folder / dep["path"]).resolve()
        if dest not in [HERE / path for path in ALLOWED] or manifest(dest)["package"]["name"] != name:
            raise ValueError(f"{key} invalid location for {name}")
    if key in {f"libs/{name}" for name in LEAVES}:
        if package["name"] != folder.name or set(package["include"]) != {
            "Cargo.toml",
            "README.md",
            "src/**",
            "examples/**",
            "tests/**",
        }:
            raise ValueError(f"{key} unexpected contents")
        if any(isinstance(x, dict) for x in package.values()) or "build" in package:
            raise ValueError(f"{key} cannot inherit settings or use a build script")
        for path in folder.rglob("*"):
            if path.is_symlink():
                raise ValueError(f"{key} external link {path}")
            if not path.is_file():
                continue
            relative = path.relative_to(folder)
            if relative.as_posix() in {"Cargo.toml", "README.md", "Cargo.lock"}:
                continue
            if relative.parts[0] not in {"src", "tests", "examples"} or path.suffix != ".rs":
                raise ValueError(f"{key} unexpected file {relative}")
            source = path.read_text(encoding="ascii")
            if re.search(
                r"\b(include(_str|_bytes)?|env|option_env)\s*!|#\s*\[\s*path\b|\bpuck_\w+::", source
            ):
                raise ValueError(f"{key} external input or product import in {relative}")
            if relative.as_posix() == "src/lib.rs" and not all(
                term in source for term in ("#![no_std]", "#![forbid(unsafe_code)]")
            ):
                raise ValueError(f"{key} must use safe core")


def cargo(root, *args):
    subprocess.run(["cargo", *args, "--offline", "--quiet"], cwd=root, check=True)


def exercise(folder):
    cargo(folder, "test")
    for example in sorted((folder / "examples").glob("*.rs")):
        cargo(folder, "run", "--example", example.stem)
    cargo(folder, "build", "--lib", "--release", "--target", TARGET)


def fail_closed(folder, key):
    for relative, added in [
        ("src/lib.rs", "\nuse puck_policy::level;\n"),
        ("Cargo.toml", '\n[dependencies]\nmissing = {path="../missing"}\n'),
    ]:
        path = folder / relative
        before = path.read_bytes()
        path.write_bytes(before + added.encode("ascii"))
        try:
            check(folder, key)
        except ValueError as error:
            print("Rejected test edit:", error)
        else:
            raise AssertionError(f"Accepted invalid {relative}")
        finally:
            path.write_bytes(before)


def extract(name, root):
    key = f"libs/{name}"
    leaf = HERE / key
    separate = root / name
    for pattern in manifest(leaf)["package"]["include"]:
        for path in leaf.glob(pattern + ("/*" if pattern.endswith("**") else "")):
            if path.is_file():
                out = separate / path.relative_to(leaf)
                out.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(path, out)
    check(separate, key)
    fail_closed(separate, key)
    exercise(separate)
    cargo(separate, "package", "--allow-dirty", "--no-verify")
    versioned = f"{name}-{manifest(separate)['package']['version']}"
    archive = Path(os.environ["CARGO_TARGET_DIR"]) / "package" / f"{versioned}.crate"
    with tarfile.open(archive) as package:
        package.extractall(root, filter="data")
    unpacked = root / versioned
    for path in separate.rglob("*"):
        if path.is_file() and path.name not in {"Cargo.toml", "Cargo.lock"}:
            assert path.read_bytes() == (unpacked / path.relative_to(separate)).read_bytes()
    exercise(unpacked)
    print(f"Passed isolated directory and Cargo package for {versioned}")


def main():
    if set(manifest(HERE)["workspace"]["members"]) != set(ALLOWED):
        raise ValueError("Update the Rust dependency allowlist for the changed workspace")
    for key in ALLOWED:
        check(HERE / key, key)
    pin = tomllib.loads((HERE / "rust-toolchain.toml").read_text(encoding="ascii"))
    versions = json.loads((HERE.parent / "third_party/versions.json").read_bytes())["rust"]
    if pin["toolchain"]["channel"] != versions["channel"] or pin["toolchain"]["targets"] != [TARGET]:
        raise ValueError("Rust pins differ from third_party/versions.json")
    os.environ["RUSTUP_TOOLCHAIN"] = pin["toolchain"]["channel"]
    with TemporaryDirectory() as temp:
        root = Path(temp)
        os.environ["CARGO_TARGET_DIR"] = str(root / "output")
        for name in sorted(LEAVES):
            extract(name, root)


if __name__ == "__main__":
    main()
