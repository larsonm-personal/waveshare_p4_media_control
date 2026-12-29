"""Single vocabulary for public wheel files and keyboard usages."""

import json
import re
import sys
from pathlib import Path

import pages

TABLE = json.loads(Path(__file__).with_suffix(".json").read_bytes())
KEYS, FILES = TABLE["keys"], TABLE["files"]
KEY_GROUPS = [
    ("Numbers", 30, 39),
    ("Letters", 4, 29),
    ("Space and symbols", 40, 57),
    ("Function keys", 58, 69),
    ("Navigation", 70, 82),
    ("Number pad", 83, 99),
    ("Other keys", 100, 101),
]
STEPS = {
    name: i
    for i, name in enumerate(
        [
            "switch",
            "light",
            "group",
            "outlet",
            "guard",
            "lead",
            "defaults",
            "scene",
            "before",
            "after",
            "ref_before",
            "ref_after",
        ],
        1,
    )
}
RELOAD = 1 << 31
REVIEW = {name: 1 << i for i, name in enumerate(("display", "pages", "scenes", "room"))}
JOBS = {
    key: i
    for i, key in enumerate(
        ("home", "favorites", "scenes", "keypad", "settings", "network", "handsets", "viewer"), 1
    )
}
TASK = {"on": 1, "required": 2, "guarded": 4}

# One projection for saved references, the expanded plan and the native
# editor. Private root objects must never flow into the switch compiler.
GROUPS = ["switches", "lighting_scenes", "subscenes", "receiver_guard", "new_scene_defaults", "all_off"]
REFERENCES = ["properties", *GROUPS]
METADATA = ["scene_worker", "volume_ceiling_db", "remotes", "roku_ir", "demo"]
ROOM = ["version", *REFERENCES, *METADATA]
PLAN = ["version", *GROUPS, "scenes"]
SKIP = [*METADATA, "display", "pages", "denon", "home_assistant"]


AUDIO = ["mode", "loudness", "compression", "dynamic-eq", "dynamic-volume"]
POWER = ["leave", "off", "on"]
PLAYERS = ["none", "disc", "shield", "roku", "phone"]


def goals():
    out = ["constexpr std::array<const char*,5> players{" + ",".join(json.dumps(p) for p in PLAYERS) + "};"]
    out.append("constexpr const char* planSections[] = {" + ",".join(map(json.dumps, REFERENCES)) + "};")
    for i, player in enumerate(PLAYERS):
        item = "off" if player == "none" else player
        out.append(f"static_assert(uint32_t(Scene::{item})=={i});")
    for i, value in enumerate(POWER):
        out.append(f"static_assert(uint32_t(av::Goal::{value})=={i});")
    out.append(f"static_assert(std::size(audioOptions)=={len(AUDIO)});")
    for i, field in enumerate(AUDIO):
        out.append(f'static_assert(std::string_view(audioOptions[{i}].key)=="{field}");')
    return "\n".join(out)


def validate():
    if sorted(k for _, start, end in KEY_GROUPS for k in range(start, end + 1)) != list(
        range(4, 4 + len(KEYS))
    ):
        raise ValueError("Key groups must cover each key once")
    for fields in (ROOM, PLAN + SKIP):
        if len(set(fields)) != len(fields) or not all(re.fullmatch("[a-z_]+", k) for k in fields):
            raise ValueError("Invalid or duplicate document field")
    if len(KEYS) != 98 or len(set(KEYS)) != len(KEYS) or not all(re.fullmatch("[a-z0-9_]+", k) for k in KEYS):
        raise ValueError("Invalid HID keyboard usage table")
    if len(FILES) != 23 or len({item["stem"] for item in FILES}) != len(FILES):
        raise ValueError("Incomplete or duplicate wheel file")
    for item in FILES:
        stem = item["stem"]
        menu = stem.startswith("pages/menu_")
        if (
            not re.fullmatch(r"(?:pages/)?[a-z_]+", stem)
            or stem.split("/")[-1].removeprefix("menu_") != item["key"]
        ):
            raise ValueError("Invalid wheel path")
        if (item["help"] is None) != menu or any(
            not s.startswith("// ") or not s.isascii() or not s.isprintable()
            for s in item["help"] or TABLE["menuHelp"]
        ):
            raise ValueError("Invalid public help")


def help_text(item):
    return json.dumps("".join(line + "\n" for line in item["help"] or TABLE["menuHelp"]))


def pairs():
    entries = [
        f'{{"{item["key"]}", "{item["stem"]}.jsonc", "{item["stem"]}.template.jsonc", {help_text(item)}}}'
        for item in FILES
    ]
    return "inline constexpr Pair pairs[] = {\n" + ",\n".join(entries) + "};\n"


def keyboard():
    groups = ", ".join(f'{{"{name}", {first}, {last}}}' for name, first, last in KEY_GROUPS)
    return (
        "inline constexpr std::string_view names[] = {" + ", ".join(map(json.dumps, KEYS)) + "};\n"
        "struct KeyGroup {const char* name; unsigned first, last;};\n"
        "inline constexpr KeyGroup groups[] = {" + groups + "};\n"
    )


def style():
    read, write = [], []
    for label, kind, source in pages.THEME:
        public = label
        parent = "value"
        if kind in ("ink", "optional"):
            parent = "colors"
        elif public.endswith("_size"):
            parent = "fonts"
            public = public.removesuffix("_size")
        field = f'{parent}.at("{public}")'
        dest = f'{parent}["{public}"]'
        if kind == "int":
            read.append(f'if ({parent}.contains("{public}")) {field}.get_to({source});')
            write.append(f"{dest} = {source};")
        else:
            read.append(f'if (colors.contains("{public}")) {source} = rgb({field});')
            if kind == "optional":
                write.append(f"if ({source}) {dest} = hexColor(*{source});")
            else:
                write.append(f"{dest} = hexColor({source});")
    return "\n".join(
        [
            "static Theme unpack(const Json& value) {",
            "Theme theme;",
            "const auto empty=Json::object();",
            'const auto& colors=value.contains("colors")?value.at("colors"):empty;',
            'const auto& fonts=value.contains("fonts")?value.at("fonts"):empty;',
            *read,
            "return theme;",
            "}",
            "Json writeTheme(const Theme& theme) {",
            "Json value;",
            'auto& colors = value["colors"];',
            'auto& fonts = value["fonts"];',
            *write,
            "return value;",
            "}",
        ]
    )


def rust():
    validate()
    colors = [n for n, k, _ in pages.THEME if k in ("ink", "optional")]
    entries = [
        f'File{{key:"{item["key"]}",name:"{item["stem"]}.jsonc", help:{help_text(item)}}}' for item in FILES
    ]
    return (
        "".join(f"const STEP_{k.upper()}: u32 = {v};\n" for k, v in STEPS.items())
        + "".join(f"const TASK_{k.upper()}: u32 = {v};\n" for k, v in TASK.items())
        + "".join(f"const JOB_{k.upper()}:u32={v};\n" for k, v in JOBS.items())
        + "".join(f"const CHANGE_{k.upper()}:u32={v};\n" for k, v in REVIEW.items())
        + f"pub const RELOAD:u32={RELOAD};\n"
        + f"const ROOM:&[&str]=&{json.dumps(ROOM)};\n"
        + f"const PLAN:&[&str]=&{json.dumps(PLAN)};\n"
        + f"const AUDIO:&[&str]=&{json.dumps(AUDIO)};\n"
        + f"const POWER:&[&str]=&{json.dumps(POWER)};\n"
        + f"const PLAYERS:&[&str]=&{json.dumps(PLAYERS)};\n"
        + f"const COLORS: &[&str] = &{json.dumps(colors)};\n"
        + f"const MENUS: &[&str] = &{json.dumps([i['key'] for i in FILES if i['help'] is None])};\n"
        + f"pub(crate) const KEY_GROUPS: &[(u8,u8)] = &{[(a, b) for _, a, b in KEY_GROUPS]};\n"
        + f"const USAGES: [&str; {len(KEYS)}] = {json.dumps(KEYS)};\n"
        f"const FILES: [File; {len(FILES)}] = [\n" + ",\n".join(entries) + "];\n"
    )


if __name__ == "__main__":
    (Path(sys.argv[1]) / "documents.rs").write_bytes(rust().encode("ascii"))
