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
LEAVES = {"confirmed-volume", "bounded-json", "touch-regions", "guarded-sequence"}
ALLOWED = {
    "app/policy": {"confirmed-volume", "bounded-json", "touch-regions", "guarded-sequence"},
    "app/ffi": {"puck-policy"},
    **{f"libs/{name}": set() for name in LEAVES},
}


def manifest(folder):
    return tomllib.loads((folder / "Cargo.toml").read_text(encoding="ascii"))


def check(folder, key):
    doc = manifest(folder)
    package = doc["package"]
    if package.get("publish") is not False:
        raise ValueError(f"{key} must be private")
    if extra := doc.keys() - {"dependencies", "package", "lib", "features"}:
        raise ValueError(f"{key} unexpected manifest sections {extra}")
    deps = doc.get("dependencies", {})
    if extra := deps.keys() - ALLOWED[key]:
        raise ValueError(f"{key} unexpected dependencies {extra}")
    for name, dep in deps.items():
        if not isinstance(dep, dict) or set(dep) != {"path"}:
            raise ValueError(f"{key} requires a local explicit dependency for {name}")
        dest = (folder / dep["path"]).resolve()
        if dest not in [HERE / path for path in ALLOWED] or manifest(dest)["package"]["name"] != name:
            raise ValueError(f"{key} invalid location for {name}")
    if key.startswith("libs/"):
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
    if not versions.items() <= pin["toolchain"].items() or versions["targets"] != [TARGET]:
        raise ValueError("Rust pins differ from third_party/versions.json")
    os.environ["RUSTUP_TOOLCHAIN"] = pin["toolchain"]["channel"]
    with TemporaryDirectory() as temp:
        root = Path(temp)
        os.environ["CARGO_TARGET_DIR"] = str(root / "output")
        for name in sorted(LEAVES):
            extract(name, root)


if __name__ == "__main__":
    main()
