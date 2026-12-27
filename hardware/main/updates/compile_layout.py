"""Compile the local maintenance buttons into the board image, independent of user settings."""

import json
import sys
from pathlib import Path

# The bounds reserve space for prompts, status and countdown text above/below
# each button group. Coordinates are vertical offsets from the screen center.
SCREENS = {
    "menu": (-77, 233, {"lan", "usb", "drive", "room"}),
    "signingIn": (35, 233, {"cancel"}),
    "login": (32, 233, {"details", "cancel"}),
    "certificate": (30, 156, {"details", "cancel"}),
    "sharing": (-22, 233, {"control", "share", "cancel"}),
    "transfer": (68, 233, {"cancel"}),
    "failed": (48, 233, {"back"}),
    "review": (78, 233, {"details", "cancel", "approve"}),
    "details": (92, 233, {"details"}),
    "settings": (83, 233, {"cancel", "approve"}),
    "wifi": (80, 233, {"cancel", "approve"}),
    "forget": (40, 233, {"cancel", "approve"}),
}


def unique(fields):
    data = dict(fields)
    if len(data) != len(fields):
        raise ValueError("Duplicate maintenance layout key")
    return data


def pair(value, path):
    if not isinstance(value, list) or len(value) != 2 or not all(type(n) is int for n in value):
        raise ValueError(f"Expected two integer pixels at {path}")
    return value


def read_pages(directory):
    return {
        path.stem: json.loads(path.read_text(encoding="ascii"), object_pairs_hook=unique)
        for path in directory.glob("*.json")
    }


def compile_layout(pages):
    if missing := SCREENS.keys() - pages.keys():
        raise ValueError(f"Missing maintenance screen: {sorted(missing)}")
    if extra := pages.keys() - SCREENS.keys():
        raise ValueError(f"Unknown maintenance screen: {sorted(extra)}")
    lines = [
        "#pragma once",
        "namespace setup_layout {",
        "enum class Id { " + ", ".join(SCREENS) + " };",
        f"using Layout = std::array<Page, {len(SCREENS)}>;",
        "inline constexpr Layout factory{{",
    ]
    for name, (top, bottom, required) in SCREENS.items():
        entries = pages[name]
        if not isinstance(entries, list):
            raise ValueError(f"Expected buttons in {name}")
        stem = "pages/setup/" + name
        lines.append(
            f'    {{"{name}", "{stem}.jsonc", "{stem}.template.jsonc", {top}, {bottom}, {len(entries)}, {{'
        )
        buttons = set()
        for index, item in enumerate(entries):
            path = f"{name}[{index}]"
            if not isinstance(item, dict) or item.keys() != {"action", "label", "center", "size"}:
                raise ValueError(f"Expected action, label, center and size at {path}")
            action, label = item["action"], item["label"]
            if not isinstance(action, str) or action not in required or action in buttons:
                raise ValueError(f"Unknown or repeated action at {path}")
            if (
                not isinstance(label, str)
                or not label.strip()
                or not label.isascii()
                or not label.isprintable()
            ):
                raise ValueError(f"Expected printable ASCII label at {path}")
            x, y = pair(item["center"], path + ".center")
            w, h = pair(item["size"], path + ".size")
            buttons.add(action)
            lines.append(
                f'        {{{action.capitalize()}, "{action}", {json.dumps(label)}, {x}, {y}, {w}, {h}}},'
            )
        if missing := required - buttons:
            raise ValueError(f"Missing actions in {name}: {sorted(missing)}")
        lines.append("    }},")
    # The C++ static_assert checks the exact same geometry rules as USB import.
    lines.extend(["}};", "} // namespace setup_layout"])
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    source, output = map(Path, sys.argv[1:])
    output.write_text(compile_layout(read_pages(source)), encoding="ascii")
