"""Generate matching C prototypes for SDK adapters from the Rust declarations."""

import argparse
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent


def declarations(files):
    types = {
        "Handle": "void*",
        "u8": "uint8_t",
        "u16": "uint16_t",
        "f32": "float",
        "f64": "double",
        "u32": "uint32_t",
        "i32": "int32_t",
        "u64": "uint64_t",
        "usize": "size_t",
        "c_void": "void",
        "c_char": "char",
        "bool": "bool",
        "": "void",
    }

    def native(ty):
        if ty and ty.startswith("*const "):
            return "const " + native(ty[7:]) + "*"
        if ty and ty.startswith("*mut "):
            return native(ty[5:]) + "*"
        if ty not in types:
            raise ValueError(f"Unsupported SDK type {ty!r}")
        return types[ty]

    header = [
        "#pragma once",
        "#include <stdint.h>",
        "#include <stddef.h>",
        "#include <stdbool.h>",
        "#ifdef __cplusplus",
        'extern "C" {',
        "#endif",
    ]
    # There is no fallback to a hand-written prototype. If a declaration
    # leaves this deliberately small C-compatible subset, stop the build.
    signatures = {}
    tags = {}
    signature = re.compile(r"\s*\(([^()]*)\)\s*(?:->\s*((?:\*(?:mut|const)\s+)*\w+))?\s*[;{]")
    for source in files:
        rust = re.sub(r"//[^\n]*", "", source.read_text(encoding="ascii"))
        for declaration in re.finditer(r"\bconst\s+(MEDIA_(?:LV|USB|BLE)_[A-Z]+_\w+)\b([^;]*);", rust):
            name, definition = declaration.groups()
            group = tuple(name.split("_")[1:3])
            kind = "LVGL" if group[0] == "LV" else group[0]
            registered = tags.setdefault(group, {})
            value = re.fullmatch(r"\s*:\s*u32\s*=\s*([0-9]+)\s*", definition)
            if not value:
                raise ValueError(f"Expected a u32 {kind} tag for {name}")
            number = int(value[1])
            if name in registered or number in registered.values() or number > 0xFFFFFFFF:
                raise ValueError(f"Invalid or duplicate {kind} tag {name}")
            registered[name] = number
            header.append(f"#define {name} {number}u")
        for function in re.finditer(r"\bfn\s+(media_\w+)\b", rust):
            name = function[1]
            match = signature.match(rust, function.end())
            if not match:
                raise ValueError(f"Unsupported SDK signature for {name} in {source}")
            args, ret = match.groups("")
            params, kinds = [], []
            for arg in args.split(","):
                if not arg.strip():
                    continue
                ident, ty = arg.split(":", 1)
                kind = native(ty.strip())
                kinds.append(kind)
                params.append(f"{kind} {ident.strip()}")
            result = native(ret)
            prototype = (result, kinds)
            if name in signatures:
                if signatures[name] != prototype:
                    raise ValueError(f"Conflicting SDK signatures for {name} in {source}")
                continue
            signatures[name] = prototype
            header.append(f"{result} {name}({', '.join(params) or 'void'});")
    return "\n".join([*header, "#ifdef __cplusplus", "}", "#endif"])


def emit(path, source):
    text = source + "\n"
    if not path.exists() or path.read_text(encoding="ascii") != text:
        path.write_text(text, encoding="ascii", newline="\n")


def font_sizes(source):
    """Read the declared sizes without relying on the validator's code."""
    match = re.search(r"(?m)^pub const FONT_SIZES:\s*&\[u8\]\s*=\s*&\[([^\]]*)\];", source)
    if not match or not re.fullmatch(r"\s*[0-9]+(?:\s*,\s*[0-9]+)*\s*,?\s*", match[1]):
        raise ValueError("Expected a nonempty FONT_SIZES array of integer literals")
    sizes = [int(n) for n in re.findall(r"[0-9]+", match[1])]
    if sizes != sorted(set(sizes)) or sizes[0] == 0 or sizes[-1] > 255:
        raise ValueError("FONT_SIZES must be strictly increasing positive byte values")
    return sizes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument(
        "--scope", choices=("product", "panel", "http", "players", "hid", "bluedroid"), default="product"
    )
    args = parser.parse_args()
    args.folder.mkdir(exist_ok=True, parents=True)
    players = HERE.parent / "clients/players/src"
    transport = HERE.parent / "clients/transport/src"
    stream_api = [players / "sdk.rs", players / "sdk/identity.rs", transport / "lib.rs"]
    http_api = [transport / "http/esp.rs"]
    panel = HERE.parent / "app/panel/src/lvgl/sdk.rs"
    header = args.folder / "media_sdk.h"
    if args.scope == "bluedroid":
        emit(
            header,
            declarations(
                [
                    HERE.parent / "probes/src/bluedroid.rs",
                    HERE.parent / "app/product/src/board/bluedroid/sdk.rs",
                ]
            ),
        )
        return
    if args.scope == "hid":
        emit(header, declarations([HERE.parent / "probes/src/hid/sdk.rs"]))
        return
    if args.scope == "players":
        emit(header, declarations(stream_api))
        return
    if args.scope == "http":
        emit(header, declarations(http_api))
        return
    source = (HERE.parent / "app/panel/src/picture.rs").read_text(encoding="ascii")
    fonts = font_sizes(source)
    cases = [f"case {px}: return &lv_font_montserrat_{px};" for px in fonts]
    # The desktop heading uses a smaller face outside the dial. Keep it
    # out of both the device image and the shared display file format.
    if 12 not in fonts:
        cases.extend(("#ifndef ESP_PLATFORM", "case 12: return &lv_font_montserrat_12;", "#endif"))
    emit(args.folder / "media_fonts.inc", "\n".join(cases))
    files = [panel]
    if args.scope == "product":
        files.extend(stream_api)
        files.extend(http_api)
        product = HERE.parent / "app/product/src"
        files.extend(sorted(product.rglob("sdk.rs")))
        files.append(product / "device/usb/link.rs")
    emit(header, declarations(files))


if __name__ == "__main__":
    main()
