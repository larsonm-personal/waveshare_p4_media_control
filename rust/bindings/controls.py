"""One ordered map for native page members, Rust validation and editor choices."""

import re
import sys
from pathlib import Path

import handsets
import pages

RING = "top right bottom left"
TILES = "top_left top_right bottom_left bottom_right"
PAD = "top_left up top_right left center right bottom_left down bottom_right"
SLOTS = []


def field(page, name, choices, dest="", style="simple", index=0):
    SLOTS.append((page, name, dest or name, choices.split(), style, index))


def array(page, positions, choices, dest, style="simple"):
    for index, name in enumerate(positions.split()):
        field(page, name, choices, f"{dest}[{index}]", style, index)


HOME = (
    "none favorites scenes settings playerKeypad mute previous next play playOnly pauseOnly navHome navBack"
)
HANDSETS = "receiverHandset tvHandset discHandset shieldHandset"
PLAY = "play playOnly pauseOnly none"
ROWS = ["screenTimeout", "sleepTimeout", "timeDisplay", "volumeTicks", "audioInfo", "videoInfo"]
SECTIONS = [
    "displayRows",
    "switches",
    "shortcuts",
    "pairEquipment",
    "networkInfo",
    "remotes",
    "saveDisplay",
    "restoreDefaults",
]
array("home", RING, HOME, "ring", "home")
field("home", "full_remote", f"fullRemote {HANDSETS} none", "fullRemote")
field("home", "center", PLAY)
field("favorites", "center", "pageBack")
field("handset", "left", "pageBack handsetZoom")
field("handset", "right", "pageBack handsetZoom")
array("handsets", TILES, f"none {HANDSETS}", "tiles")
field("handsets", "center", "pageBack")
array("scenes", TILES, "none scene1 scene2 scene3 scene4", "tiles", "scene")
field("scenes", "top", "home settings")
field("scenes", "bottom", "home settings")
field("scenes", "center", "off none")
field("scenes", "retry", "retryOff none")
field("scenes", "cancel", "cancelScene none")
array("keypad", PAD, "none navBack navHome previous next navUp navDown navLeft navRight select", "keys")
field("keypad", "done", "home pageBack")
field("keypad", "transport", PLAY)
array("receiver", RING, "mute louder quieter screenOff none", "ring")
field("remote", "top", "controlShield none")
field("remote", "left", "previous next none")
field("remote", "right", "previous next none")
field("remote", "bottom", "settings")
field("remote", "exit", "back")
field("remote", "unpaired", "settings")
field("remote", "saved", "connectRemote")
field("remote", "ready", "useRemote")
field("remote", "active", "play none")
field("step", "arm", "armStep none")
field("step", "cancel", "cancelStep")
field("step", "bottom", "quieter")
field("observer", "bottom", "settings none")
field("network", "back", "pageBack")
field("settings", "bottom", "home scenes pageBack")


# Small, cold validation projection. Use the same field order as the page
# planner for compound types. Only resolved actions cross, never programs.
RINGS = {
    "home": "b.home.ring",
    "favorites": "b.favorites.ring",
    "scenes": "b.scenes.tiles",
    "handsets": "b.handsets.tiles",
    "receiver": "b.receiver.ring",
    "remote": "puck::ButtonSet{Key::controlShield,b.remote.right,b.remote.bottom,b.remote.left}",
    "step": "puck::ButtonSet{b.step.cancel,Key::none,b.step.bottom,Key::none}",
}
BARS = {
    "launcher": "b.home.remoteButton",
    "top": "b.scenes.topBar",
    "bottom": "b.scenes.bottomBar",
    "back": "b.network.bar",
    "observer": "b.observer.bar",
    "done": "b.keypad.regions.done",
    "transport": "b.keypad.regions.transport",
    **{k: "c.handset." + k for k in ("left", "right", "feedback", "track")},
}
SHAPES = [
    *((name, "ring", f"b.{name}.regions,{keys}") for name, keys in RINGS.items()),
    *((name, "rect", field) for name, field in BARS.items()),
    ("header", "int", "c.handset.headerHeight"),
    ("title", "at", "c.handset.title"),
    ("pad", "pad", "b.keypad"),
    ("settings", "list", "c.settings.geometry"),
    ("menu", "list", "c.menus[i].geometry"),
]


def geometry():
    """Emit paired, checked accessors. Each menu is indexed in file order by the caller."""
    widths = {key: len(parts.split()) for key, parts in pages.PARTS.items()}
    widths.update(
        int=1, ring=1 + 4 * (widths["sector"] + 1), pad=9 * (widths["circle"] + 1), list=3 + widths["rect"]
    )
    native = [
        "static std::vector<int32_t> shapeWords(const puck::PageBindings& b, const puck::PageContent& c) {",
        "std::vector<int32_t> data;",
        "auto scalar=[&](int32_t n){data.push_back(n);};",
    ]
    for shape, kind in (("rect", "Rectangle"), ("sector", "Sector"), ("circle", "Circle"), ("at", "Readout")):
        members = "".join(f"scalar(v.{name});" for name in pages.PARTS[shape].split())
        native.append(f"auto {shape}=[&](const puck::ui::{kind}& v){{{members}}};")
    native.extend(
        [
            "auto ring=[&](const puck::ui::RingRegions& r,const puck::ButtonSet& keys){scalar(r.center);"
            "for(const auto& s:r.sectors)sector(s);for(auto k:keys)scalar(int32_t(k));};",
            "auto pad=[&](const puck::PageBindings::Keypad& v){"
            "for(const auto& s:v.regions.circles)circle(s);for(auto k:v.keys)scalar(int32_t(k));};",
            "auto list=[&](const puck::ui::ListGeometry& g){scalar(g.y);scalar(g.width);"
            "scalar(g.height);rect(g.exit);};",
        ]
    )
    methods = []
    size = 0
    for name, kind, field in SHAPES:
        width = widths[kind]
        if name == "menu":
            native.append("for(size_t i=0;i<c.menus.size();++i)")
            methods.append(f"fn menu(&self,i:usize)->List{{List::read(&self.0[{size}+i*{width}..])}}")
            size += width * menu_count()
        else:
            ty = {"int": "i32", "rect": "Rect", "at": "At", "pad": "Pad", "ring": "Ring", "list": "List"}[
                kind
            ]
            expr = f"self.0[{size}]" if kind == "int" else f"{ty}::read(&self.0[{size}..])"
            methods.append(f"fn {name}(&self)->{ty}{{{expr}}}")
            size += width
        native.append(f"{'scalar' if kind == 'int' else kind}({field});")
    native.insert(2, f"data.reserve({size});static_assert(puck::menuNames.size()=={menu_count()});")
    native.extend(["return data;", "}"])
    names = [
        f"const {k}:[&str;{len(v.split())}]={v.split()!r};".replace("'", '"')
        for k, v in (("DIRECTIONS", RING), ("TILES", TILES), ("CIRCLES", PAD))
    ]
    source = [f"pub const GEOMETRY_WORDS:usize={size};", *names, "impl Geometry<'_>{", *methods, "}"]
    return "\n".join(native), "\n".join(source)


def menu_count():
    import documents

    return sum(f["stem"].startswith("pages/menu_") for f in documents.FILES)


# Readout and caption names already follow the renderer's layout fields.
# Exclude ListLayout metadata, which is nested under the separate list key.
ROLES = tuple(name.lower() for name in handsets.ROLES)


def content_fields():
    result = {}
    for page, (_, fields) in pages.PAGES.items():
        for _, kind, field in fields:
            if kind not in ("at", "str") or not field.startswith("layout."):
                continue
            name = field.removeprefix("layout.")
            if page in ("Choices", "Browser", "Settings") and name in ("title", "exitLabel"):
                continue
            group = "readouts" if kind == "at" else "captions"
            result.setdefault(page.lower(), {}).setdefault(group, []).append(name)
    # The picker also reads labels and icons through the role table.
    result["handsets"] = {"captions": ["back", "missing"]}
    return result


def content_native():
    out = ["template<class Content> void visit(Json& doc,Content& layout){", "Fields f(doc);"]
    for page, groups in content_fields().items():
        out.append(f'f.open("{page}");')
        for names in groups.values():
            out.extend(f'f.field("{name}",layout.{page}.{name});' for name in names)
    out.append("}")
    out.append(f"static_assert(puck::handsetRoles.size()=={len(ROLES)});")
    for i, role in enumerate(ROLES):
        out.append(f'static_assert(std::string_view(puck::handsetRoles[{i}])=="{role}");')
    return "\n".join(out)


def content_rust():
    def names(fields):
        return "&[" + ",".join(f'"{name}"' for name in fields) + "]"

    out = [f"pub(super) const ROLES:&[&str]={names(ROLES)};", "const CONTENT:&[(&str,&str,&[&str])]=&["]
    for page, groups in content_fields().items():
        for group, fields in groups.items():
            out.append(f'("{page}","{group}",{names(fields)}),')
    out.append("];")
    return "\n".join(out)


HEADER = Path(__file__).resolve().parents[2] / "src/ui/action_names.h"
ACTIONS = [
    ("none", "none"),
    ("home", "home"),
    ("favorites", "favorites"),
    ("scenes", "scenes"),
    ("settings", "settings"),
    ("player keypad", "playerKeypad"),
    ("page.back", "pageBack"),
    ("player.up", "navUp"),
    ("player.down", "navDown"),
    ("player.left", "navLeft"),
    ("player.right", "navRight"),
    ("player.select", "select"),
    ("player.home", "navHome"),
    ("player.back", "navBack"),
    ("play", "playOnly"),
    ("pause", "pauseOnly"),
    ("play/pause", "play"),
    ("previous", "previous"),
    ("next", "next"),
    ("mute", "mute"),
    ("select scene 1", "scene1"),
    ("select scene 2", "scene2"),
    ("select scene 3", "scene3"),
    ("select scene 4", "scene4"),
    ("all off", "off"),
    ("retry off", "retryOff"),
    ("cancel scene", "cancelScene"),
    ("louder", "louder"),
    ("quieter", "quieter"),
    ("screen off", "screenOff"),
    ("control shield", "controlShield"),
    ("connect remote", "connectRemote"),
    ("use remote", "useRemote"),
    ("exit remote", "back"),
    ("arm step", "armStep"),
    ("cancel step", "cancelStep"),
    ("display.rows", "displayRows"),
    ("switches.open", "switches"),
    ("shortcuts.open", "shortcuts"),
    ("pairing.open", "pairEquipment"),
    ("network.open", "networkInfo"),
    ("full remote", "fullRemote"),
    ("handset.zoom", "handsetZoom"),
    ("ir.open", "remotes"),
    ("display.save", "saveDisplay"),
    ("defaults.review", "restoreDefaults"),
    ("screen timeout", "screenTimeout"),
    ("deep sleep", "sleepTimeout"),
    ("playback time", "timeDisplay"),
    ("volume ring", "volumeTicks"),
    ("audio format", "audioInfo"),
    ("video format", "videoInfo"),
]
DESTINATIONS = {
    "home": "home",
    "favorites": "favorites",
    "scenes": "scenes",
    "settings": "settings",
    "handsets": "fullRemote",
    "keypad": "playerKeypad",
}
COMMANDS = [
    "pageBack",
    "navHome",
    "navBack",
    "navUp",
    "navDown",
    "navLeft",
    "navRight",
    "select",
    "handsetZoom",
]
KINDS = {k: i for i, k in enumerate(("key", "scene", "handset", "light", "switch", "compress", "choose"), 1)}
SITES = {k: i for i, k in enumerate(("simple", "scene", "ring", "shortcut", "favorite"), 1)}


def action_names():
    rows = "\n".join(f'    {{"{word}",Key::{key}}},' for word, key in ACTIONS)
    return (
        """// Generated by rust/bindings/controls.py --write. C++17, no runtime dependency.
// clang-format off
#pragma once
#include "actions.h"
#include <optional>
#include <string_view>

namespace puck {
struct ActionName {
    const char* text;
    Key key;
};
inline constexpr ActionName actionNames[] = {
"""
        + rows
        + """
};

constexpr std::optional<Key> namedAction(std::string_view text) {
    for (const auto& word : actionNames)
        // cppcheck-suppress useStlAlgorithm
        if (text == word.text)
            return word.key;
    return {};
}
} // namespace puck
// clang-format on
"""
    )


def actions_native():
    out = [f"constexpr std::array<Destination,{len(DESTINATIONS)}> destinations{{{{"]
    out.extend(f'{{"{page}",Key::{key}}},' for page, key in DESTINATIONS.items())
    out.append("}};")
    out.append("constexpr std::array commands{" + ",".join("Key::" + k for k in COMMANDS) + "};")
    values = handsets.VALUES["compression"].split()
    out.append(f"static_assert(std::size(equipment_button::compressionLevels)=={len(values)});")
    for i, word in enumerate(values):
        out.append(f'static_assert(std::string_view(equipment_button::compressionLevels[{i}].id)=="{word}");')
    return "\n".join(out)


def actions_rust():
    def keys(items):
        return "&[" + ",".join("Key::" + pages.pascal(k) for k in items) + "]"

    def pairs(items):
        return "&[" + ",".join(f'("{name}",Key::{pages.pascal(key)})' for name, key in items) + "]"

    names = {k: s for s, k in ACTIONS}
    out = [
        f"const WORDS:&[(&str,Key)]={pairs(ACTIONS)};",
        f"const DEST:&[(&str,Key)]={pairs(DESTINATIONS.items())};",
        f"const COMMANDS:&[(&str,Key)]={pairs([(names[k], k) for k in COMMANDS])};",
        f"const HOME:&[Key]={keys(HOME.split())};",
        f"const HANDSETS:&[Key]={keys(HANDSETS.split())};",
        "const LEVELS:&[&str]=&[" + ",".join(handsets.groups(handsets.VALUES["compression"])) + "];",
    ]
    for group, values in (("BIND", KINDS), ("SITE", SITES)):
        out.extend(f"const {group}_{k.upper()}:u32={v};" for k, v in values.items())
    return "\n".join(out)


def validate():
    if (
        len({n for n, _ in ACTIONS}) != len(ACTIONS)
        or len({k for _, k in ACTIONS}) != len(ACTIONS)
        or any(k not in pages.KEYS for _, k in ACTIONS)
    ):
        raise ValueError("Invalid or duplicate action")
    for groups in content_fields().values():
        for names in groups.values():
            if len(set(names)) != len(names) or not all(re.fullmatch(r"[a-z_]+", n) for n in names):
                raise ValueError("Invalid layout field")
    seen = set()
    members = set()
    for page, name, dest, choices, style, index in SLOTS:
        if (page, name) in seen or (page, dest) in members:
            raise ValueError("Duplicate control")
        seen.add((page, name))
        members.add((page, dest))
        if not re.fullmatch("[a-z_]+", page) or not re.fullmatch("[a-z_]+", name):
            raise ValueError("Invalid page or control name")
        if not re.fullmatch(r"[a-zA-Z]+(?:\[\d\])?", dest) or style not in ("simple", "scene", "home"):
            raise ValueError("Invalid control destination")
        if not choices or len(choices) != len(set(choices)) or not set(choices) <= set(pages.KEYS):
            raise ValueError("Invalid control choices")
        if not 0 <= index < 9:
            raise ValueError("Invalid control position")


def native():
    validate()
    body = [
        f"using Slots = std::array<Slot,{len(SLOTS)}>;",
        "static Slots slots(Definition& page) { return {{",
    ]
    for page, name, dest, _, style, index in SLOTS:
        body.append(f'{{"{page}","{name}",page.bindings.{page}.{dest},Site::{style},{index}}},')
    body.append("}}; }")
    for i, key in enumerate(pages.KEYS):
        body.append(f"static_assert(uint32_t(Key::{key})=={i});")
    for keys, name in [(ROWS, "settingsKeys"), (SECTIONS, "sectionKeys")]:
        body.append(f"static_assert(puck::{name}.size()=={len(keys)});")
        for i, key in enumerate(keys):
            body.append(f"static_assert(puck::{name}[{i}]==Key::{key});")
    body.append(geometry()[0])
    return "\n".join(body)


def rust():
    validate()

    def keys(items):
        return "&[" + ",".join("Key::" + pages.pascal(k) for k in items) + "]"

    items = [f"const FIELDS:[Control;{len(SLOTS)}]=["]
    for page, name, _, choices, style, index in SLOTS:
        items.append(
            f'Control{{page:"{page}",name:"{name}",choices:{keys(choices)},'
            f"ring:{str(style == 'home').lower()},index:{index}}},"
        )
    items.extend(["];", f"const ROWS:&[Key]={keys(ROWS)};", f"const SECTIONS:&[Key]={keys(SECTIONS)};"])
    return "\n".join(items)


if __name__ == "__main__":
    if sys.argv[1:] == ["--write"]:
        validate()
        HEADER.write_bytes(action_names().encode("ascii"))
        sys.exit(0)
    (Path(sys.argv[1]) / "actions.rs").write_bytes(actions_rust().encode("ascii"))
    (Path(sys.argv[1]) / "controls.rs").write_bytes(rust().encode("ascii"))
    (Path(sys.argv[1]) / "content.rs").write_bytes(content_rust().encode("ascii"))
    (Path(sys.argv[1]) / "geometry.rs").write_bytes(geometry()[1].encode("ascii"))
