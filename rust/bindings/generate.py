"""Emit matching C11, C++17 and Rust session bindings from contract.py."""

import hashlib
import json
import re
import sys
from pathlib import Path

import contract as spec
import controls
import documents
import handsets
import pages

HERE = Path(__file__).resolve().parent
C_TYPES = {"u8": "uint8_t", "u32": "uint32_t", "i32": "int32_t", "u64": "uint64_t"}
C_TYPES.update({"usize": "size_t", "*const u8": "const uint8_t *", "*mut u8": "uint8_t *"})
WIDTH = {"u32": 4, "i32": 4, "u64": 8}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def fields(text):
    result = [part.split(":") for part in text.split()]
    require(len(result) == len({name for name, _ in result}), "Duplicate field")
    for name, _ in result:
        require(re.fullmatch("[a-z][a-z0-9_]*", name), "Invalid identifier")
    return result


def layouts(pointer=4):
    units = {unit: kind for kind, names in spec.UNITS.items() for unit in names}
    result = {}
    for record, (producer, attributes) in spec.RECORDS.items():
        require(producer in {"rust", "native"}, f"Unspecified producer of {record}")
        data = {}
        offset, alignment = 0, 1
        for name, unit in fields(attributes):
            if unit in result:
                kind = unit
                size, align = result[unit]["bytes"], result[unit]["align"]
            else:
                require(unit in units, f"Missing or unknown unit {unit}")
                kind = units[unit]
                size = align = WIDTH.get(kind, pointer)
            require(offset % align == 0, f"Unexpected padding before {record}.{name}")
            alignment = max(alignment, align)
            data[name] = {"type": kind, "offset": offset, "unit": unit}
            offset += size
        require(offset and offset % alignment == 0, f"Missing trailing alignment for {record}")
        result[record] = {"fields": data, "bytes": offset, "align": alignment, "producer": producer}
    return result


def contract():
    documents.validate()
    controls.validate()
    for name, group in spec.TAGS.items():
        values = list(group.values())
        require(len(values) == len(set(values)), f"Duplicate tag in {name}")
        require(all(0 <= value < 2**32 for value in values), f"Invalid {name}")
    require(
        spec.TAGS["mode"] == {"device": 1, "documents": 2, "demo": 3, "trial": 4}, "Unsupported session mode"
    )
    require(0 < spec.STATE_BYTES <= 65536 and spec.STATE_ALIGN == 8, "Missing storage bound")
    paint = spec.PAINT
    require(
        set(paint["fields"]) == set(spec.TAGS["op"]) == {"box", "arc", "text", "image", "thumb", "list"},
        "Missing drawing operation",
    )
    require(all(0 < code < 65536 for code in spec.TAGS["op"].values()), "Invalid draw tag")
    require(
        paint["limits"] == {"ops": 1024, "text": 65536, "points": 64, "info": 1, "rows": 256},
        "Invalid frame bound",
    )
    require(
        paint["fonts"] == sorted(set(paint["fonts"])) and all(0 < font <= 64 for font in paint["fonts"]),
        "Invalid font",
    )
    for fields_for_op in paint["fields"].values():
        names = fields_for_op.split()
        require(
            len(names) == len(set(names)) == 5
            and all(re.fullmatch("[a-z]+(?:_[a-z]+)*", name) for name in names),
            "Invalid draw fields",
        )
    g = spec.GEOMETRY
    require(g["vertices"] == 64 and g["count"] == 128, "Layout bound mismatch")
    names = {"keys", "polygon", "image", "width", "height", "x", "y"}
    require(g.keys() - {"vertices", "count"} == names, "Missing geometry mapping")
    require(all(re.fullmatch("[A-Za-z]+", g[k]) for k in names), "Invalid geometry field")
    d = spec.DENON
    require(d["thread"] == "owner" and d["cleanup"] == "borrow", "Unsafe lifetime")
    require(d["header"] == "denon/avr.h" and d["api"] == 1, "Unknown library")
    require(d["range"] == [-160, 36], "Missing or unsupported range")
    require(d["error"] == "blocked" and d["null"] == "unavailable", "Missing failure policy")
    require([x[1] for x in d["observation"]] == ["optional_db", "optional_bool"], "Missing field mapping")
    require({x[0] for x in d["commands"]} == {"set_volume", "set_mute"}, "Missing command")
    require(len(d["commands"]) == 2, "Ambiguous command")
    for tag, name, unit in d["commands"]:
        require((tag, unit) in {("set_volume", "half_db"), ("set_mute", "bit")}, "Bad converter")
        require(re.fullmatch("[A-Za-z]+", name), "Ambiguous overload")
    for name, _ in d["observation"]:
        require(re.fullmatch("[A-Za-z]+", name), "Invalid field")
    require(len(d["properties"]) == len(spec.TAGS["prop"]) == 10, "Missing option family")
    require([prop for prop, _, _ in d["properties"]] == list(spec.TAGS["prop"]), "Unhandled property")
    require(d["limit"] == 64 and d["token_bytes"] == 256, "Missing batch bound")
    for _, item, converter in d["properties"]:
        require(re.fullmatch("[A-Za-z]+", item), "Invalid variant")
        require(
            converter
            in {
                "power",
                "half_db",
                "menu",
                "bool:enabled",
                "bool:muted",
                "token:mode",
                "token:input",
                "token:dynamic-volume",
                "token:compression",
            },
            "Missing conversion",
        )
    return {
        "generator": 2,
        "revision": spec.RULES,
        "state": [spec.STATE_BYTES, spec.STATE_ALIGN],
        "tags": spec.TAGS,
        "records": layouts(),
        "records64": layouts(8),
        "imports": spec.IMPORTS,
        "exports": spec.EXPORTS,
        "denon": d,
        "geometry": g,
        "catalog": (handsets.KEYS, handsets.VALUES, handsets.TAGS),
        "documents": documents.TABLE,
        "targets": (documents.PLAYERS, documents.AUDIO, documents.POWER),
        "content": controls.content_rust(),
        "actions": controls.actions_rust(),
        "controls": (
            controls.SLOTS,
            controls.ROWS,
            controls.SECTIONS,
            controls.SHAPES,
            controls.geometry()[1],
        ),
        "page_fields": {"keys": pages.KEYS, "pages": pages.PAGES, "theme": pages.THEME},
        "paint": paint,
    }


def signature(text):
    c, rust, args = [], [], []
    for name, item in fields(text):
        kind = item.lstrip("*&")
        require(kind in C_TYPES or kind in spec.RECORDS, "Unsupported argument")
        native = C_TYPES.get(kind, kind)
        if item.startswith("*"):
            native += " *"
            kind = "*mut " + kind
        elif item.startswith("&"):
            native = f"const {native} *"
            kind = "*const " + kind
        c.append(f"{native} {name}")
        rust.append(f"{name}: {kind}")
        args.append(name)
    return ", ".join(c), ", ".join(rust), ", ".join(args)


def emit(schema, fingerprint):
    c = [
        "#pragma once",
        "#include <stddef.h>",
        "#include <stdint.h>",
        "#ifdef __cplusplus",
        "#define PK_ASSERT(x) static_assert(x, #x)",
        "#define PK_ALIGN(T) alignof(T)",
        'extern "C" {',
        "#else",
        "#define PK_ASSERT(x) _Static_assert(x, #x)",
        "#define PK_ALIGN(T) _Alignof(T)",
        "#endif",
        f"#define PK_FINGERPRINT UINT64_C(0x{fingerprint})",
    ]
    rust = [f"pub const PK_FINGERPRINT: u64 = 0x{fingerprint};"]
    constants = {
        "PK_STATE_BYTES": spec.STATE_BYTES,
        "PK_STATE_ALIGN": spec.STATE_ALIGN,
        "PK_AVR_LIMIT": spec.DENON["limit"],
        "PK_AVR_TOKEN": spec.DENON["token_bytes"],
    }
    for name, value in schema["paint"]["limits"].items():
        constants["PK_MAX_" + name.upper()] = value
    fonts = " | ".join(map(str, schema["paint"]["fonts"]))
    rust.append(f"pub fn valid_font(px: u32) -> bool {{ matches!(px, {fonts}) }}")
    for domain, tags in schema["tags"].items():
        for key, value in tags.items():
            constants[f"PK_{domain}_{key}".upper()] = value
    for key, value in constants.items():
        c.append(f"#define {key} {value}u")
        rust.append(f"pub const {key}: u32 = {value};")
    for name, layout in schema["records"].items():
        c.append("typedef struct {")
        rust += [
            "#[repr(C)]",
            "#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]",
            f"pub struct {name} {{",
        ]
        for attr, item in layout["fields"].items():
            kind = item["type"]
            c.append(f"    {C_TYPES.get(kind, kind)} {attr}; /* {item['unit']} */")
            rust.append(f"    pub {attr}: {kind},")
        c.append(f"}} {name};")
        rust.append("}")

        def assertions(record, name=name):
            pairs = [
                (f"sizeof({name})", f"size_of::<{name}>()", record["bytes"]),
                (f"PK_ALIGN({name})", f"align_of::<{name}>()", record["align"]),
            ]
            for attr, item in record["fields"].items():
                pairs.append((f"offsetof({name}, {attr})", f"offset_of!({name}, {attr})", item["offset"]))
            return pairs

        for (left, right, small), (_, _, large) in zip(
            assertions(layout), assertions(schema["records64"][name]), strict=True
        ):
            if small == large:
                c_value = rust_value = str(small)
            else:
                c_value = f"(sizeof(void*) == 8 ? {large} : {small})"
                rust_value = f'if cfg!(target_pointer_width = "64") {{ {large} }} else {{ {small} }}'
            c.append(f"PK_ASSERT({left} == {c_value});")
            rust.append(f"const _: () = assert!(core::mem::{right} == {rust_value});")
    for name, (params, purpose) in schema["imports"].items():
        native, abi, _ = signature(params)
        c += [f"/* {purpose} */", f"uint32_t pk_{name}({native});"]
        # The Rust-only test binary has no native client. An accidental call must fail closed.
        rust += [
            "#[cfg(not(test))]",
            f'unsafe extern "C" {{ pub fn pk_{name}({abi}) -> u32; }}',
            "#[cfg(test)]",
            f'pub unsafe extern "C" fn pk_{name}({abi}) -> u32 {{',
            f"    let _ = ({signature(params)[2]}); PK_STATUS_UNAVAILABLE",
            "}",
        ]
    for name, (params, purpose) in schema["exports"].items():
        native, abi, args = signature(params)
        c += [f"/* {purpose} */", f"uint32_t pk_{name}({native});"]
        rust += [
            f"/// {purpose}",
            "/// # Safety",
            "/// See the session storage and borrowing contract.",
            "#[unsafe(no_mangle)]",
            f'pub unsafe extern "C" fn pk_{name}({abi}) -> u32 {{',
            f"    unsafe {{ super::{name}({args}) }}",
            "}",
        ]
    c += ["#ifdef __cplusplus", "}", "#endif", "#undef PK_ASSERT", "#undef PK_ALIGN"]
    return {"puck_abi.h": "\n".join(c), "abi.rs": "\n".join(rust)}


def avr():
    parse, options, canonical, variants = [], [], [], []
    for prop, name, conversion in spec.DENON["properties"]:
        tag = "PK_PROP_" + prop.upper()
        variants.append(name)
        cpp_type = "denon::" + name
        kind, _, data = conversion.partition(":")
        if kind == "token":
            decode = f'if (o.value == 0) return parseSetting("{data}", t);'
            encode = f"return {{token(denon::name(*v)), {tag}, 0}};"
            canonical.append(f"    if (auto p=std::get_if<{name}>(&c)) return literal(name(*p));")
        elif kind == "menu":
            decode = "if (o.value == 0) return parseMenuKey(t);"
            encode = ""
        elif kind == "half_db":
            decode = (
                "if (t.empty() && o.value >= puck::abi::minLevel && o.value <= puck::abi::maxLevel) "
                f"return {name}{{double(o.value) * 0.5}};"
            )
            encode = f"{{ int32_t level; if (halfDb(v->db, level)) return {{{{}}, {tag}, level}}; }}"
        elif kind == "power":
            decode = (
                "if (t.empty() && (o.value == 0 || o.value == 1)) "
                "return o.value ? Power::on : Power::standby;"
            )
            encode = f"return {{{{}}, {tag}, int32_t(*v == denon::Power::on)}};"
        else:
            decode = f"if (t.empty() && (o.value == 0 || o.value == 1)) return {name}{{o.value != 0}};"
            encode = f"return {{{{}}, {tag}, int32_t(v->{data})}};"
        parse.append(f"    case {tag}:\n        {decode}\n        break;")
        if encode:
            options.append(f"    if (const auto* v = std::get_if<{cpp_type}>(&c)) {encode}")
    body = (HERE / "avr.cpp.in").read_text(encoding="ascii")
    return (
        body.replace("@PARSE@", "\n".join(parse))
        .replace("@CANONICAL@", "\n".join(canonical))
        .replace("@VARIANTS@", ", ".join(variants)),
        "\n".join(options),
    )


def native():
    d = spec.DENON
    regions = (HERE / "regions.hpp.in").read_text(encoding="ascii")
    for key, value in spec.GEOMETRY.items():
        regions = regions.replace(f"@{key.upper()}@", str(value))
    regions = regions.replace("@DEVICES@", handsets.switches(handsets.ROLES, "Family"))
    regions = regions.replace("@ACTIONS@", handsets.switches(handsets.ACTIONS, "Assignment"))
    template = (HERE / "session.hpp.in").read_text(encoding="ascii").replace("@REGIONS@", regions)
    commands = []
    for tag, name, unit in d["commands"]:
        valid, value = {
            "half_db": ("value >= minLevel && value <= maxLevel", "value / 2.0"),
            "bit": ("value == 0 || value == 1", "value != 0"),
        }[unit]
        commands.append(
            f"    case PK_EFFECT_{tag.upper()}:\n"
            f"        if ({valid}) return denon::{name}{{{value}}};\n        break;"
        )
    return (
        template.replace("@OPTIONS@", avr()[1])
        .replace("@DB@", d["observation"][0][0])
        .replace("@MUTE@", d["observation"][1][0])
        .replace("@HEADER@", d["header"])
        .replace("@COMMANDS@", "\n".join(commands))
        .replace("@MIN@", str(d["range"][0]))
        .replace("@MAX@", str(d["range"][1]))
    )


def paint():
    formats = []
    calls = []
    for key, operands in spec.PAINT["fields"].items():
        tag = "PK_OP_" + key.upper()
        names = ["x", "y", *operands.split()]
        params = ", ".join(("int32_t " if i < 4 else "uint32_t ") + name for i, name in enumerate(names))
        formats.append(f"inline PkOp {key}({params}) {{ return {{{tag}, {', '.join(names)}}}; }}")
        calls.append(f"case {tag}: return sink.{key}(op.x, op.y, op.w, op.h, op.paint, op.a, op.b);")
    fonts = spec.PAINT["fonts"]
    template = (HERE / "paint.inc.in").read_text(encoding="ascii")
    return (
        template.replace("@FACTORIES@", "\n".join(formats))
        .replace("@DISPATCH@", "\n".join(calls))
        .replace("@FONTS@", "\n".join(f"case {n}: return lv_font_montserrat_{n};" for n in fonts))
        .replace("@SIZES@", "\n".join(f"if (&font == &lv_font_montserrat_{n}) return {n};" for n in fonts))
    )


def generate(out):
    schema = contract()
    pin = hashlib.sha256(json.dumps(schema, sort_keys=True).encode("ascii")).hexdigest()[:16]
    outputs = emit(schema, pin)
    outputs["puck_transport.hpp"] = (HERE / "transport.hpp.in").read_text(encoding="ascii")
    outputs["puck_documents.hpp"] = (
        (HERE / "documents.hpp.in")
        .read_text(encoding="ascii")
        .replace(
            "@REVIEW_TABLE@",
            ",\n".join(
                f'{{"{name}", PK_SECTION_{name.upper()}, PK_DOCUMENT_CHANGE_{name.upper()}}}'
                for name in documents.REVIEW
            ),
        )
        .replace("@PREVIEW_LABELS@", ",".join(json.dumps(key.title()) for key in documents.JOBS))
        .replace("@ASSET_ROLES@", ",".join(f'"{name}"' for name in controls.ROLES))
    )
    outputs["puck_switches.inc"] = (
        (HERE / "switches.inc.in")
        .read_text(encoding="ascii")
        .replace("@PLAN@", ",".join(map(json.dumps, documents.PLAN)))
        .replace("@SKIP@", ",".join(map(json.dumps, documents.SKIP)))
    )
    outputs["puck_actions.inc"] = controls.actions_native()
    outputs["puck_content.inc"] = controls.content_native()
    outputs["puck_controls.inc"] = controls.native()
    outputs["puck_goals.inc"] = documents.goals()
    outputs["puck_style.inc"] = documents.style()
    outputs["puck_files.inc"] = documents.pairs()
    outputs["puck_keyboard.inc"] = documents.keyboard()
    outputs["puck_session.hpp"] = native()
    outputs["puck_avr.inc"] = avr()[0]
    outputs["puck_paint.inc"] = paint()
    outputs["puck_pages.inc"] = pages.native()
    checks = [
        f"static_assert(uint32_t({t}::{key}) == PK_{domain.upper()}_{key.upper()});"
        for domain, t in (("tab", "View"), ("reset", "Restore"), ("save", "DisplaySave"))
        for key in spec.TAGS[domain]
    ]
    outputs["puck_shortcut.inc"] = (HERE / "shortcut.inc.in").read_text(encoding="ascii")
    outputs["puck_menu.inc"] = (
        (HERE / "menu.inc.in").read_text(encoding="ascii").replace("@ASSERT@", "\n".join(checks))
    )
    assertions = []
    for domain in ("device", "power", "phase"):
        for key in spec.TAGS[domain]:
            cpp = f"av::{domain.title()}::{key.replace('tv_input', 'tvInput')}"
            assertions.append(f"static_assert(uint32_t({cpp}) == PK_{domain.upper()}_{key.upper()});")
    assertions.extend(
        f"static_assert(uint32_t(av::Goal::{goal}) == PK_POWER_{goal.upper()});" for goal in ("off", "on")
    )
    assertions.append("static_assert(uint32_t(av::Goal::leave) == PK_POWER_UNKNOWN);")
    outputs["puck_scene.inc"] = "\n".join(assertions)
    for file in (
        "puck_switches.inc",
        "puck_actions.inc",
        "puck_content.inc",
        "puck_controls.inc",
        "puck_goals.inc",
        "puck_style.inc",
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
    ):
        outputs[file] += f'\nstatic_assert(PK_FINGERPRINT == UINT64_C(0x{pin}), "Mixed controller bindings");'
    sources = [
        HERE / "generate.py",
        HERE / "contract.py",
        HERE / "controls.py",
        HERE / "documents.py",
        HERE / "documents.json",
        HERE / "pages.py",
        HERE / "handsets.py",
        *sorted(HERE.glob("*.in")),
    ]
    schema.update(
        fingerprint=pin,
        inputs={
            p.name: hashlib.sha256(p.read_text(encoding="ascii").encode("ascii")).hexdigest() for p in sources
        },
        lines={name: len(data.splitlines()) for name, data in outputs.items()},
    )
    outputs["abi.json"] = json.dumps(schema, indent=2)
    out.mkdir(exist_ok=True, parents=True)
    previous = out / "abi.json"
    if previous.is_file():
        old = json.loads(previous.read_bytes())
        for file in old.get("lines", {}).keys() - outputs.keys():
            if re.fullmatch(r"puck_[a-z0-9_]+\.(?:inc|hpp|h)", file):
                (out / file).unlink(missing_ok=True)
    for file, value in outputs.items():
        (out / file).write_bytes((value + "\n").encode("ascii"))


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
