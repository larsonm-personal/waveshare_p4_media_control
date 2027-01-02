"""Check the private Rust graph and exercise each leaf as an unrelated consumer."""

import argparse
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
    "ir-records",
    "home-observer",
    "handset-artwork",
    "avr-control",
    "media-keys",
    "player-wire",
    "confirmed-volume",
    "bounded-json",
    "touch-regions",
    "guarded-sequence",
}
ALLOWED = {
    "probes": {"denon-client", "disc-client", "hid-input", "media-transport", "puck-panel", "puck-dial"},
    "desktop": {
        "assistant-client",
        "denon-client",
        "disc-client",
        "hid-input",
        "ir-picker",
        "ir-records",
        "json-values",
        "media-transport",
        "puck-config",
        "puck-monitor",
        "puck-panel",
        "puck-dial",
        "puck-policy",
        "puck-room",
        "puck-sim",
        "puck-tools",
    },
    "checks": {
        "assistant-client",
        "denon-client",
        "hid-input",
        "json-values",
        "media-transport",
        "puck-config",
        "puck-controller",
        "puck-panel",
        "puck-policy",
        "puck-room",
    },
    "tools": {
        "puck-config",
        "puck-dial",
        "puck-policy",
        "puck-room",
        "puck-sim",
        "avr-control",
        "home-observer",
        "json-values",
    },
    "libs/ir-match": {"ir-records", "ir-picker"},
    "libs/ir-picker": set(),
    "libs/json-values": {"bounded-json"},
    "app/dial": {"touch-regions"},
    "app/monitor": {"avr-control", "puck-dial", "puck-policy", "puck-room"},
    "app/panel": {"puck-dial"},
    "hid": {"media-keys"},
    "app/config": {
        "puck-dial",
        "puck-policy",
        "avr-control",
        "home-observer",
        "bounded-json",
        "json-values",
        "ir-records",
    },
    "app/room": {"puck-dial", "puck-policy", "puck-config", "avr-control", "home-observer", "json-values"},
    "app/sim": {
        "puck-dial",
        "puck-policy",
        "puck-config",
        "puck-room",
        "avr-control",
        "confirmed-volume",
        "hid-input",
        "media-keys",
    },
    "app/controller": {
        "puck-config",
        "puck-room",
        "puck-dial",
        "puck-policy",
        "puck-panel",
        "avr-control",
        "json-values",
    },
    "app/profiles": {
        "ir-records",
        "hid-input",
        "assistant-client",
        "json-values",
        "media-transport",
        "player-clients",
        "puck-config",
        "puck-policy",
    },
    "app/equipment": {
        "assistant-client",
        "denon-client",
        "json-values",
        "media-transport",
        "player-clients",
        "puck-config",
        "puck-room",
        "puck-policy",
        "puck-profiles",
    },
    "app/update": set(),
    "app/webmin": {"bounded-json", "json-values", "puck-dial", "puck-policy"},
    "app/storage": {
        "handset-artwork",
        "json-values",
        "media-transport",
        "puck-config",
        "puck-dial",
        "puck-policy",
        "puck-profiles",
    },
    "app/product": {
        "ir-history",
        "ir-match",
        "ir-records",
        "hid-input",
        "assistant-client",
        "avr-control",
        "denon-client",
        "json-values",
        "media-transport",
        "player-clients",
        "puck-config",
        "puck-controller",
        "puck-equipment",
        "puck-monitor",
        "puck-panel",
        "puck-dial",
        "puck-policy",
        "puck-profiles",
        "puck-room",
        "puck-sim",
        "puck-storage",
        "puck-update",
        "puck-webmin",
    },
    "app/policy": {"confirmed-volume", "bounded-json", "puck-dial", "guarded-sequence"},
    "clients/ir-history": {"ir-match", "ir-records", "bounded-json"},
    "clients/transport": set(),
    "clients/denon": {"avr-control", "media-transport"},
    "clients/disc": {"media-transport", "player-wire"},
    "clients/assistant": {"bounded-json", "home-observer", "json-values", "media-transport"},
    "clients/players": {"bounded-json", "json-values", "media-transport", "player-wire"},
    **{f"libs/{name}": set() for name in LEAVES},
}
TESTS = {
    "app/profiles": {"hid-input"},
    "app/config": {"handset-artwork", "touch-regions"},
    "app/sim": {"puck-panel"},
    "tools": {"puck-panel", "puck-sim"},
}
TEST_EXTERNAL = {"app/update": {"sha2"}, "libs/ir-match": {"serde_json"}}
EXTERNAL = {
    "app/policy": {"serde"},
    "app/panel": {"itoa"},
    "app/config": {"serde", "serde_json", "zeroize"},
    "libs/handset-artwork": {"roxmltree", "serde_json"},
    "app/sim": {"serde_json"},
    "app/controller": {"serde", "serde_json"},
    "app/profiles": {"serde", "serde_json", "zeroize", "subtle"},
    "libs/json-values": {"serde_json", "zeroize"},
    "app/storage": {"flate2"},
    "app/update": {"crc32fast", "serde_json"},
    "app/product": {"serde", "serde_json", "base64", "zeroize", "flate2", "crc32fast"},
    "app/webmin": {"zeroize", "subtle"},
    "checks": {"serde_json"},
    "desktop": {"serde", "serde_json", "time"},
    "libs/ir-match": {"crc32fast"},
    "libs/ir-picker": {"cxx"},
    "hid": {"hidparser"},
    "clients/ir-history": {"esphome-client", "tokio", "snow"},
    "clients/transport": {"zeroize"},
    "clients/denon": {"httparse", "roxmltree"},
    "clients/assistant": {"serde", "serde_json", "zeroize"},
    "clients/players": {"zeroize"},
}
BUILD = {
    "libs/ir-picker": {"cxx-build"},
    "app/config": {"puck-policy", "serde", "serde_json"},
    "app/storage": {"flate2", "sha2", "serde_json"},
}
PLATFORM = {
    "desktop": {"cfg(windows)": {"windows-sys"}},
    "app/storage": {'cfg(not(target_os = "espidf"))': {"sha2"}},
    "app/profiles": {'cfg(not(target_os = "espidf"))': {"sha2"}},
    "clients/transport": {"cfg(windows)": {"windows-sys"}},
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


def check_picker(folder, doc):
    if doc.get("features") != {"beamhound": ["dep:cxx", "dep:cxx-build"]}:
        raise ValueError("IR matching must be opt-in")
    for section, dep in [("dependencies", "cxx"), ("build-dependencies", "cxx-build")]:
        spec = doc.get(section, {}).get(dep)
        if not isinstance(spec, dict) or spec.get("optional") is not True:
            raise ValueError(f"IR filtering must work without {dep}")
    for path in (folder / "src").rglob("*.rs"):
        if re.search(r"\bpuck_\w+::", path.read_text(encoding="ascii")):
            raise ValueError(f"Product import in ir-picker/{path.relative_to(folder)}")


def check_local(folder, key, name, dep):
    if not isinstance(dep, dict) or "path" not in dep or set(dep) - {"path", "features", "optional"}:
        raise ValueError(f"{key} requires a local explicit dependency for {name}")
    dest = (folder / dep["path"]).resolve()
    if dest not in [HERE / path for path in ALLOWED] or manifest(dest)["package"]["name"] != name:
        raise ValueError(f"{key} invalid location for {name}")


def check(folder, key):
    doc = manifest(folder)
    package = doc["package"]
    if package.get("publish") is not False:
        raise ValueError(f"{key} must be private")
    sections = {"dependencies", "package", "lib", "features"}
    if key in ("probes", "desktop", "checks", "hid", "libs/ir-picker", "app/product", "app/controller"):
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
    if key in TESTS or key in TEST_EXTERNAL:
        sections.add("dev-dependencies")
        for name, dep in doc.get("dev-dependencies", {}).items():
            if name in TEST_EXTERNAL.get(key, set()) and registry(dep):
                continue
            if name not in TESTS.get(key, set()):
                raise ValueError(f"{key} unexpected test dependency {name}")
            check_local(folder, key, name, dep)
    if extra := doc.keys() - sections:
        raise ValueError(f"{key} unexpected manifest sections {extra}")
    deps = doc.get("dependencies", {})
    for target, configuration in doc.get("target", {}).items():
        if target not in PLATFORM[key] or set(configuration) != {"dependencies"}:
            raise ValueError(f"Unexpected platform section in {key}")
        for name, spec in configuration["dependencies"].items():
            if name not in PLATFORM[key][target] or not registry(spec):
                raise ValueError(f"Invalid dependency for {key} on {target}: {name}")
    if key == "libs/ir-picker":
        check_picker(folder, doc)
    if (
        key == "app/policy"
        and "serde" in deps
        and (not isinstance(deps["serde"], dict) or deps["serde"].get("optional") is not True)
    ):
        raise ValueError("Switch plan serialization must stay optional")
    external = EXTERNAL.get(key, set())
    if extra := deps.keys() - ALLOWED[key] - external:
        raise ValueError(f"{key} unexpected dependencies {extra}")
    for name, dep in deps.items():
        if name in external:
            if not registry(dep):
                raise ValueError(f"{key} invalid registry dependency {name}")
            continue
        check_local(folder, key, name, dep)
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
    name = manifest(folder)["package"]["name"]
    if name == "handset-artwork":
        cargo(folder, "test", "--features", "map")
        cargo(folder, "build", "--lib", "--release", "--target", TARGET, "--features", "map")
    if name == "avr-control":
        cargo(folder, "test", "--features", "alloc")
    for example in sorted((folder / "examples").glob("*.rs")):
        cargo(folder, "run", "--example", example.stem)
    cargo(folder, "build", "--lib", "--release", "--target", TARGET)


def fail_closed(folder, key):
    for relative, added in [
        ("src/lib.rs", "\nuse puck_policy::level;\n"),
        ("Cargo.toml", '\n[dependencies.missing]\npath = "../missing"\n'),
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


def extract(name, root, *, beamhound=False):
    key = f"libs/{name}"
    leaf = HERE / key
    separate = root / name
    for pattern in manifest(leaf)["package"]["include"]:
        for path in leaf.glob(pattern + ("/*" if pattern.endswith("**") else "")):
            if path.is_symlink():
                raise ValueError(f"External link in package {path}")
            if path.is_file():
                out = separate / path.relative_to(leaf)
                out.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(path, out)
    if name in ("ir-picker", "handset-artwork"):
        # Keep external dependencies on the workspace pins. Cargo prunes
        # unrelated entries when it first resolves this detached package.
        shutil.copyfile(HERE / "Cargo.lock", separate / "Cargo.lock")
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
    if beamhound:
        cargo(unpacked, "test", "--features", "beamhound")
        cargo(unpacked, "run", "--features", "beamhound", "--bin", "ir_picker_tests")
    print(f"Passed isolated directory and Cargo package for {versioned}")


def resolved(package, *args):
    """Cargo resolves optional and target dependencies separately for each root."""
    tree = subprocess.check_output(
        [
            "cargo",
            "tree",
            "--locked",
            "--offline",
            "-p",
            package,
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p}|{f}",
            *args,
        ],
        cwd=HERE,
        text=True,
    )
    features = {}
    for row in tree.splitlines():
        name, _, flags = row.removesuffix(" (*)").partition("|")
        features.setdefault(name.split()[0], set()).update(flags.split(","))
    if package not in features:
        raise ValueError(f"Missing Cargo root {package}")
    return features


def check_clients():
    # Resolve one root at a time. A workspace build unifies features and
    # could hide an accidental HTTP requirement or missing packet support.
    exclusions = {
        "denon-client": {"home-observer", "player-wire", "json-values", "bounded-json", "serde_json"},
        "assistant-client": {"avr-control", "roxmltree", "player-wire"},
        "disc-client": {
            "avr-control",
            "roxmltree",
            "home-observer",
            "json-values",
            "bounded-json",
            "serde_json",
        },
        "player-clients": {"avr-control", "roxmltree", "home-observer", "windows-sys"},
    }
    for package, forbidden in exclusions.items():
        graph = resolved(package)
        other_clients = exclusions.keys() - {package}
        if extra := graph.keys() & (forbidden | other_clients):
            raise ValueError(f"{package} pulls in another protocol: {sorted(extra)}")
        needs_http = package != "player-clients"
        if ("http" in graph["media-transport"]) != needs_http:
            raise ValueError(f"{package} enabled the wrong transport")
    receiver = resolved("puck-probes", "--features", "receiver")
    if extra := receiver.keys() & {
        "disc-client",
        "player-clients",
        "assistant-client",
        "player-wire",
        "home-observer",
    }:
        raise ValueError(f"The receiver probe pulls in {sorted(extra)}")


def check_boundaries():
    check_clients()
    # Check the resolved graph too. A dependency of a dependency must not
    # quietly introduce the product, a transport or a renderer.
    io = {
        "puck-product",
        "puck-desktop",
        "puck-panel",
        "windows-sys",
        "media-transport",
        "denon-client",
        "disc-client",
        "assistant-client",
        "player-clients",
    }
    for package in ("puck-config", "puck-room", "puck-sim", "puck-tools"):
        graph = resolved(package)
        forbidden = io | {"hid-input", "media-keys", "ir-picker", "handset-artwork", "roxmltree"}
        if package in {"puck-room", "puck-config"}:
            forbidden |= {"puck-sim", "puck-tools"}
            if "scene-drafts" in graph["puck-config"]:
                raise ValueError(f"{package} should not retain editable scene sources")
        if "dashboard" in graph.get("puck-sim", set()):
            raise ValueError(f"{package} enables the optional simulator dashboard")
        if "reports" in graph.get("puck-room", set()):
            raise ValueError(f"{package} enables equipment report serialization")
        if package == "puck-config":
            forbidden.add("puck-room")
        if extra := graph.keys() & forbidden:
            raise ValueError(f"{package} pulls in {sorted(extra)}")
    # Running the same page plans in a small application must not need
    # equipment rules, serialized documents or a command dispatcher.
    raw = resolved("ir-match")
    if extra := raw.keys() - {"ir-match", "ir-records", "crc32fast", "cfg-if"}:
        raise ValueError(f"Raw IR timing search includes {sorted(extra)}")
    art = resolved("handset-artwork")
    if extra := art.keys() - {"handset-artwork", "roxmltree", "memchr"}:
        raise ValueError(f"Standalone handset artwork includes {sorted(extra)}")
    dial = resolved("puck-dial")
    if dial.keys() != {"puck-dial", "touch-regions"}:
        raise ValueError(f"Unexpected dial dependencies {sorted(dial)}")
    monitor = resolved("puck-monitor")
    if monitor.keys() != dial.keys() | {"puck-monitor", "avr-control"}:
        raise ValueError(f"Read-only receiver pulled in {sorted(monitor)}")
    trial = resolved("puck-monitor", "--features", "step")
    if extra := trial.keys() & (io | {"puck-controller", "puck-sim", "puck-tools"}):
        raise ValueError(f"Receiver step trial depends on {sorted(extra)}")
    panel = resolved("puck-panel", "--all-features")
    if panel.keys() != dial.keys() | {"puck-panel", "itoa"}:
        raise ValueError(f"Unexpected drawing dependencies {sorted(panel)}")
    protocol = resolved("puck-webmin")
    if extra := protocol.keys() & (
        io
        | {
            "puck-profiles",
            "puck-equipment",
            "puck-controller",
            "puck-storage",
            "puck-config",
            "puck-room",
            "puck-sim",
            "puck-tools",
            "puck-update",
        }
    ):
        raise ValueError(f"Webmin protocol depends on {sorted(extra)}")
    controller = resolved("puck-controller")
    if extra := controller.keys() & ((io - {"puck-panel"}) | {"puck-sim", "puck-tools", "puck-monitor"}):
        raise ValueError(f"The dial cannot open device sessions or load a simulator: {sorted(extra)}")
    if "graphics" in controller["puck-panel"]:
        raise ValueError("A headless controller must work without LVGL")
    for package in ("puck-profiles", "puck-equipment", "puck-storage"):
        graph = resolved(package)
        forbidden = {
            "puck-product",
            "puck-desktop",
            "puck-tools",
            "puck-sim",
            "puck-controller",
            "puck-panel",
            "disc-client",
            "hid-input",
            "media-keys",
        }
        if package in {"puck-profiles", "puck-storage"}:
            forbidden |= {"puck-equipment", "puck-room"}
        if extra := graph.keys() & forbidden:
            raise ValueError(f"{package} depends on {sorted(extra)}")
    for package in ("puck-desktop", "puck-checks"):
        graph = resolved(package, "--all-features")
        if package == "puck-desktop" and "puck-controller" in graph:
            raise ValueError("The desktop must build without the live controller")
        if extra := graph.keys() & {
            "puck-product",
            "puck-profiles",
            "puck-equipment",
            "puck-storage",
            "puck-update",
            "puck-webmin",
            "player-clients",
        }:
            raise ValueError(f"{package} depends on device services {sorted(extra)}")
    for target in ("board", "emulator"):
        graph = resolved("puck-product", "--features", f"graphics,live,{target}")
        if extra := graph.keys() & {
            "disc-client",
            "puck-sim",
            "puck-tools",
            "puck-desktop",
            "puck-monitor",
            "hid-input",
            "media-keys",
            "cxx",
        }:
            raise ValueError(f"Live {target} pulls in {sorted(extra)}")
        practice = {"ir-history", "ir-match", "ir-picker", "esphome-client", "snow"}
        if target == "board" and practice & graph.keys():
            raise ValueError("The fictional IR receiver is emulator-only")
        if "beamhound" in graph.get("ir-picker", set()):
            raise ValueError("The P4 must use the Rust-only IR filter")
        if "scene-drafts" in graph["puck-config"] or "serde" in graph["puck-policy"]:
            raise ValueError(f"Live {target} enables offline editing or plan export")
        if graph["puck-controller"] & {"recording", "layout-check"}:
            raise ValueError(f"Live {target} enables replay or diagnostics")
    print(
        "Checked independent clients, Webmin protocol, the offline stack, dial, "
        "desktop tools and both live feature sets"
    )


def check_individual():
    """Build tests with just the package's own features and test dependencies."""
    for member in sorted(ALLOWED):
        package = manifest(HERE / member)["package"]["name"]
        print(f"Checking {package} individually", flush=True)
        subprocess.run(
            [
                "cargo",
                "clippy",
                "--offline",
                "--locked",
                "--quiet",
                "--no-deps",
                "--all-targets",
                "--package",
                package,
                "--",
                "-D",
                "warnings",
            ],
            check=True,
            cwd=HERE,
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--individual",
        action="store_true",
        help="After graph checks run Clippy on each package with its own defaults, without packaging",
    )
    mode.add_argument(
        "--beamhound",
        action="store_true",
        help="Also test the packaged matcher with C++17 and BEAMHOUND_SOURCE",
    )
    mode.add_argument(
        "--graph-only",
        action="store_true",
        help="Check package boundaries without building or unpacking crates",
    )
    args = parser.parse_args()
    if set(manifest(HERE)["workspace"]["members"]) != set(ALLOWED):
        raise ValueError("Update the Rust dependency allowlist for the changed workspace")
    for key in ALLOWED:
        check(HERE / key, key)
    pin = tomllib.loads((HERE / "rust-toolchain.toml").read_text(encoding="ascii"))
    versions = json.loads((HERE.parent / "third_party/versions.json").read_bytes())["rust"]
    if pin["toolchain"]["channel"] != versions["channel"] or pin["toolchain"]["targets"] != [TARGET]:
        raise ValueError("Rust pins differ from third_party/versions.json")
    os.environ["RUSTUP_TOOLCHAIN"] = pin["toolchain"]["channel"]
    check_boundaries()
    if args.graph_only:
        return
    if args.individual:
        check_individual()
        return
    with TemporaryDirectory() as temp:
        root = Path(temp)
        os.environ["CARGO_TARGET_DIR"] = str(root / "output")
        for name in sorted(LEAVES):
            extract(name, root)
        extract("ir-picker", root, beamhound=args.beamhound)


if __name__ == "__main__":
    main()
