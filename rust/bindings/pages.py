"""Read-only page inputs. C++ projections and typed Rust accessors share one order."""

import re
import sys
from pathlib import Path

KEYS = [
    "none",
    "home",
    "scenes",
    "settings",
    "off",
    "scene1",
    "scene2",
    "scene3",
    "scene4",
    "mute",
    "quieter",
    "louder",
    "motion",
    "power",
    "wake",
    "scrollUp",
    "scrollDown",
    "screenTimeout",
    "sleepTimeout",
    "timeDisplay",
    "volumeTicks",
    "audioInfo",
    "videoInfo",
    "remotes",
    "back",
    "row1",
    "row2",
    "row3",
    "row4",
    "row5",
    "saveDisplay",
    "connectRemote",
    "useRemote",
    "controlShield",
    "screenOff",
    "navUp",
    "navDown",
    "navLeft",
    "navRight",
    "navBack",
    "navHome",
    "select",
    "previous",
    "next",
    "play",
    "playOnly",
    "pauseOnly",
    "irTop",
    "irRight",
    "irBottom",
    "irLeft",
    "equipmentTop",
    "equipmentRight",
    "equipmentBottom",
    "equipmentLeft",
    "restoreDefaults",
    "confirmDefaults",
    "cancelDefaults",
    "switches",
    "shortcuts",
    "playerKeypad",
    "retryOff",
    "armStep",
    "cancelStep",
    "pairEquipment",
    "networkInfo",
    "fullRemote",
    "receiverHandset",
    "tvHandset",
    "discHandset",
    "shieldHandset",
    "handsetZoom",
    "pageBack",
    "displayRows",
    "closeMenu",
    "cancelScene",
    "favorites",
]


def fields(root, names, kind="int", prefix=""):
    return [(prefix + re.sub(r"([A-Z])", r"_\1", n).lower(), kind, root + "." + n) for n in names.split()]


def icons(names):
    return [("icon_" + n.lower(), "str", "LV_SYMBOL_" + n) for n in names.split()]


THEME = [
    *fields("theme", "text secondary accent warning", "ink"),
    *fields("theme", "background button highlight track onAccent border", "optional"),
    *fields("theme", "labelSize sceneSize readoutSize buttonRadius progressHeight"),
]

LEVEL = [
    *fields("face", "muted warning", "bool", "is_"),
    *fields("face", "source volume units audio detail video time notice", "str"),
    *fields("face", "level progress"),
    *fields("face.settings", "volumeRing showAudio showVideo", "bool"),
    *fields("layout", "source volume", "at", "at_"),
    *fields("layout", "muted", "str", "word_"),
]

PROGRESS = fields("layout", "progress percent time", "at", "at_")
ROLES = [
    ("role", "str4", "pages.handsets.roles[i].label"),
    ("missing", "str", "pages.handsets.missing"),
]
RING = [
    ("center", "int", "ring.regions.center"),
    ("sector", "sector4", "ring.regions.sectors[i]"),
    ("key", "key4", "ring.ring[i]"),
    ("name", "str4", "face.activeRing().labels[i]"),
    ("reason", "str4", 'face.equipmentBlock[i] ? face.equipmentBlock[i] : ""'),
    ("blocked", "bool4", "face.equipmentBlock[i]!=nullptr"),
    ("scene", "str4", "face.sceneTiles[i].label"),
    ("allows", "bool12", "face.playerFilter.allows(Key(int(Key::navUp)+i))"),
    *fields("face.controls", "volume playback navigation", "bool", "can_"),
    *fields("face", "playing playbackKnown", "bool"),
    ("hub", "key", "bindings.center"),
    *icons("MUTE VOLUME_MAX LIST SETTINGS PLAY PAUSE PREV NEXT PLUS MINUS"),
]
LIST = [
    *fields("layout", "title exitLabel", "str", "list_"),
    *fields("layout.geometry", "y width height", "int", "list_"),
    ("exit", "rect", "layout.geometry.exit"),
    ("position", "int", "face.list.position()"),
    ("count", "int", "face.list.count"),
    *icons("LEFT"),
]
VIEWER = [
    ("toast", "str", "overlay->feedback"),
    ("banner", "rect", "pages.handset.feedback"),
]
MENU = [
    *LIST,
    ("bottom", "key", "face.menuBindings().back"),
    ("select", "bool", "face.menuBindings().select"),
    ("confirm", "bool", "face.restore==Restore::confirm"),
    *icons("RIGHT"),
]
STATUS = [
    ("assigned", "bool4", "face.handsets[i]"),
    ("is_warning", "bool", "face.warning"),
    ("notice", "str", "face.notice"),
    ("is_muted", "bool", "face.muted"),
]
SHAPE = [
    ("center", "int", "bindings.regions.center"),
    ("sector", "sector4", "bindings.regions.sectors[i]"),
]
READOUT = [
    *LEVEL,
    *PROGRESS,
    *fields("layout", "audio detail notice video badge", "at", "at_"),
    ("word_status", "str", "layout.status"),
]
# The declarations before a field group bind only views into native data.
# No application decision, label formatting or hidden credential is borrowed.
PAGES = {
    "Home": (
        """
    const auto& layout=pages.home;
    const auto& bindings=face.pages.home;
    const auto& ring=bindings;
    """,
        [
            *LEVEL,
            *PROGRESS,
            *RING,
            ("assigned", "bool4", "face.handsets[i]"),
            *ROLES,
            *fields("layout", "audio video notice", "at", "at_"),
            *fields("layout", "play pause", "str", "word_"),
            ("preset", "str", "face.preset"),
            ("shortcut", "key", "bindings.fullRemote"),
            ("shortcut_area", "rect", "bindings.remoteButton"),
        ],
    ),
    "Settings": (
        """
    const auto& layout=pages.settings;
    const auto& bindings=face.pages.settings;
    """,
        [
            *LIST,
            ("sections", "key8", "bindings.sections[i]"),
            ("display", "key6", "bindings.rows[i]"),
            ("bottom", "key", "bindings.bottom"),
            *fields("face", "restore displaySave"),
            *fields(
                "face",
                "resetStockFiles observerSettings hasSwitches hasRemotes hasShortcuts hasPairing",
                "bool",
            ),
            ("network", "bool", "face.network.has_value()"),
            ("screen_secs", "int", "face.settings.darkAfter/1000"),
            ("sleep_secs", "int", "face.settings.sleepAfter/1000"),
            *fields("face.settings", "volumeRing showAudio showVideo elapsed", "bool"),
            *fields(
                "layout",
                "screen sleep playback volume audio video pairing network "
                "shortcuts switches ir browse save restore",
                "str",
                "word_",
            ),
            *icons("SETTINGS REFRESH RIGHT OK SAVE"),
        ],
    ),
    "Blank": (
        "",
        [
            ("dark", "bool", "face.screen==Screen::dark"),
            ("observer", "str", "face.observer"),
            ("observer_settings", "bool", "face.observerSettings"),
        ],
    ),
    "Choices": (
        """const auto& layout=face.listLayout();
        rows(page,face.choices.rows);""",
        [
            *MENU,
            ("title", "str", "face.choices.title"),
            ("back", "str", "face.choices.back"),
            *fields("face.choices", "cursor current"),
            ("settings_choices", "bool", "face.view==View::choices"),
        ],
    ),
    "Browser": (
        """const auto& layout=face.listLayout();
        rows(page,face.menu.rows);""",
        [*MENU, ("title", "str", "face.menu.title")],
    ),
    "Network": (
        """const auto& layout=pages.network;
        const auto& info=face.network.value();""",
        [
            *fields("info", "ssid ip hint webmin", "str", "info_"),
            *fields("info", "bars"),
            *fields(
                "layout",
                "heading wifi signal checking ssid ip top_rule off hint instructions webmin "
                "login bottom_rule build",
                "at",
                "at_",
            ),
            *fields(
                "layout",
                "title wireless waiting disconnected no_address address disabled open sign_in back",
                "str",
                "word_",
            ),
            ("stamp", "str", "ui::buildLabel()"),
            ("exit", "rect", "face.pages.network.bar"),
            ("bottom", "key", "face.pages.network.back"),
            *icons("LEFT"),
        ],
    ),
    "Favorites": (
        """const auto& layout=pages.favorites;
        const auto& bindings=face.pages.favorites;
        const auto& ring=bindings;""",
        [
            *RING,
            *STATUS,
            *fields("layout", "heading notice", "at", "at_"),
            *fields("layout", "title back", "str", "word_"),
            *icons("LEFT"),
        ],
    ),
    "Scenes": (
        "const auto& bindings=face.pages.scenes;",
        [
            *SHAPE,
            ("key", "key4", "bindings.tiles[i]"),
            ("scene", "str4", "face.sceneTiles[i].label"),
            ("scene_icon", "int4", "face.sceneTiles[i].icon"),
            ("chosen", "bool4", "face.sceneTiles[i].selected"),
            ("hub", "key", "bindings.center"),
            *fields("bindings", "top bottom retry cancel", "key", "action_"),
            *fields("bindings", "topBar bottomBar", "rect"),
            *fields("face", "canTurnOff canRetryOff scenePending", "bool"),
            *fields("face", "notice detail", "str"),
            ("is_warning", "bool", "face.warning"),
            *icons("VIDEO PLAY IMAGE BLUETOOTH LIST OK HOME SETTINGS REFRESH WARNING POWER"),
        ],
    ),
    "Receiver": (
        """const auto& layout=pages.receiver;
        const auto& bindings=face.pages.receiver;
        const auto& ring=bindings;""",
        [
            *READOUT,
            *[item for item in RING if item[0] != "hub"],
            ("assigned", "bool4", "face.handsets[i]"),
            ("shortcut", "key", "face.pages.home.fullRemote"),
            ("shortcut_area", "rect", "face.pages.home.remoteButton"),
            ("home_view", "bool", "face.view==View::home"),
        ],
    ),
    "Observer": (
        "const auto& layout=pages.observer;",
        [
            *READOUT,
            *fields("layout", "observer format header mode", "at", "at_"),
            *fields("face", "observer mediaFormat", "str"),
            ("observer_settings", "bool", "face.observerSettings"),
            ("bottom", "key", "face.pages.observer.bottom"),
            ("top_bar", "rect", "ui::topBar"),
            ("exit", "rect", "face.pages.observer.bar"),
            ("center", "int", "ui::hub"),
            *icons("EYE_OPEN SETTINGS"),
        ],
    ),
    "Playback": (
        "const auto& layout=pages.playback;",
        [
            *fields("layout", "observer source percent time detail audio video badge", "at", "at_"),
            *fields("layout", "status unavailable", "str", "word_"),
            *fields("face", "observer source detail time audio video notice", "str"),
            ("is_warning", "bool", "face.warning"),
            ("progress", "int", "face.progress"),
            *icons("EYE_OPEN"),
        ],
    ),
    "Step": (
        """const auto& layout=pages.step;
        const auto& bindings=face.pages.step;""",
        [
            *LEVEL,
            *SHAPE,
            ("can_volume", "bool", "face.controls.volume"),
            ("step_action", "key", "face.stepAction"),
            *fields("bindings", "arm cancel bottom", "key", "action_"),
            *fields("layout", "audio detail zone", "at", "at_"),
            ("word_status", "str", "layout.status"),
            *icons("MINUS"),
        ],
    ),
    "Remote": (
        """const auto& layout=pages.remote;
        const auto& bindings=face.pages.remote;
        const auto& ring=bindings;
        const ButtonSet keys{Key::none,bindings.right,Key::none,bindings.left};""",
        [
            *STATUS,
            *[item for item in RING if item[0] not in ("hub", "key")],
            ("key", "key4", "keys[i]"),
            ("remote_state", "int", "face.remote"),
            *fields("bindings", "top bottom exit unpaired saved ready active", "key", "action_"),
            *fields("layout", "heading source notice", "at", "at_"),
            ("word_title", "str", "layout.title"),
            *fields("face", "source detail", "str"),
            *icons("WIFI BLUETOOTH LEFT"),
        ],
    ),
    "Keypad": (
        "const auto& bindings=face.pages.keypad;",
        [
            *STATUS,
            *[
                item
                for item in RING
                if item[0]
                in ("allows", "can_playback", "can_navigation", "can_volume", "scene", "name", "blocked")
            ],
            ("buttons", "key9", "bindings.keys[i]"),
            ("circles", "circle9", "bindings.regions.circles[i]"),
            *fields("bindings.regions", "done transport", "rect", "at_"),
            *fields("bindings", "done transport", "key", "action_"),
            ("standalone", "bool", "face.standaloneKeypad"),
            ("source", "str", "face.source"),
            ("active_label", "str", "puck::name(face.active)"),
            ("remote_state", "int", "face.remote"),
            ("lit_key", "key", "face.highlight"),
            *icons("UP DOWN LEFT RIGHT PREV NEXT BLUETOOTH PLAY PAUSE"),
        ],
    ),
    "Picker": (
        """
    const auto& bindings=face.pages.handsets;
    """,
        [
            ("assigned", "bool4", "overlay->installed[i]"),
            *ROLES,
            *VIEWER,
            ("key", "key4", "bindings.tiles[i]"),
            ("hub", "key", "bindings.center"),
            ("sector", "sector4", "bindings.regions.sectors[i]"),
            ("center", "int", "bindings.regions.center"),
            ("symbol", "str4", "pages.handsets.roles[i].icon"),
            ("back", "str", "pages.handsets.back"),
            *icons("VOLUME_MAX IMAGE VIDEO PLAY LEFT"),
        ],
    ),
    "Handset": (
        """
    const auto& layout=pages.handset;
    const auto& view=overlay->view;
    """,
        [
            *VIEWER,
            *fields("layout", "headerHeight"),
            *fields("layout", "left right track", "rect", "at_"),
            *fields("layout", "title", "at", "at_"),
            *fields("face.pages.handset", "left right", "key"),
            ("back", "str", "layout.back"),
            ("role_label", "str", "overlay->title"),
            ("scale", "str", "overlay->scale"),
            ("slot", "int", "overlay->slot"),
            ("origin", "bounds", "view"),
            ("minimum", "int", "view.min_y"),
            ("maximum", "int", "view.max_y"),
            *icons("LEFT"),
        ],
    ),
}


# Scalar words and borrowed labels. Each page carries only the groups it uses.
# Validation and accessors come from exactly the same layout as the native writer.
PARTS = {
    "rect": "x y width height",
    "at": "x y width",
    "circle": "x y radius",
    "bounds": "left top width height",
    "sector": "inner outer start end",
}
TYPES = {
    "int": "i32",
    "ink": "u32",
    "optional": "Option<u32>",
    "str": "&'a str",
    "bool": "bool",
    "key": "Key",
    "rect": "Rect",
    "bounds": "Rect",
    "at": "At",
    "circle": "Circle",
    "sector": "Sector",
}


def catalog():
    uses = {}
    counts = {}
    for page, (_, items) in PAGES.items():
        counts[page] = [0, 0]
        for name, spec, expr in THEME + items:
            kind = spec.rstrip("0123456789")
            repeat = int(spec[len(kind) :] or 1)
            if (
                not re.fullmatch("[a-z][a-z0-9_]*", name)
                or kind not in TYPES
                or repeat not in (1, 4, 6, 8, 9, 12)
            ):
                raise ValueError(f"Invalid field {name}: {spec}")
            old, n, pos = uses.setdefault(name, (kind, repeat, {}))
            if page in pos or (old, n) != (kind, repeat):
                raise ValueError(f"Inconsistent page column {page}.{name}")
            col = int(kind == "str")
            pos[page] = counts[page][col], expr
            counts[page][col] += repeat * len(PARTS.get(kind, "one").split())
    return counts, uses


def pascal(name):
    return name[:1].upper() + name[1:]


def native():
    sizes, uses = catalog()
    code = ["namespace puck::ui::picture {", "using namespace puck;"]
    for typ, names in (
        ("RemoteState", ["unpaired", "saved", "ready", "active"]),
        ("Scene", ["off", "disc", "shield", "roku", "phone"]),
    ):
        code += [f"static_assert(uint32_t({typ}::{k})=={i});" for i, k in enumerate(names)]
    code += [f"static_assert(uint32_t(Key::{k})=={i});" for i, k in enumerate(KEYS)]
    code += [
        "struct PageFields {",
        f"int32_t words[{max(a[0] for a in sizes.values())}];",
        f"PkBytes labels[{max(a[1] for a in sizes.values())}];",
        """std::vector<PkMenuRow> entries;
        template<class Rows> void rows(PkPage& page,const Rows& rows) {
            if(rows.size()>PK_MAX_ROWS)throw std::length_error("Menu too long");
            entries.clear();
            entries.reserve(rows.size());
            for(const auto& row:rows)
                entries.push_back({abi::token(row.title),abi::token(row.note),row.opens,row.localOnly});
            page.rows=abi::bytes(entries.data(),entries.size()*sizeof(PkMenuRow));
        }""",
        "void read(PkPage& page,const Face& face,const OverlayFacts* overlay){",
        "page.rows={};",
        "const auto& theme=face.settings.theme;",
        "const auto& pages=face.pages.content();",
        "switch(page.kind) {",
    ]
    for name, (before, _) in PAGES.items():
        code += [f"case PK_PAGE_{name.upper()}: {{", before]
        for kind, repeat, pos in uses.values():
            if name not in pos:
                continue
            start, expr = pos[name]
            if repeat > 1:
                code.append(f"for(int i=0;i<{repeat};++i){{")
            parts = PARTS.get(kind, "").split()
            size = len(parts) or 1
            for j, part in enumerate(parts or [""]):
                index = str(start + j) + (f"+i*{size}" if repeat > 1 else "")
                val = f"{expr}.{part}" if part else expr
                if kind == "str":
                    code.append(f"labels[{index}]=abi::token({val});")
                    continue
                if kind == "optional":
                    val = f"({expr} ? int32_t(*{expr}) : -1)"
                code.append(f"words[{index}]=int32_t({val});")
            if repeat > 1:
                code.append("}")
        n, s = sizes[name]
        code += [
            f"page.numbers=abi::bytes(words,{n}*sizeof(*words));",
            f"page.labels=abi::bytes(labels,{s}*sizeof(*labels));",
            "return; }",
        ]
    code += [
        'default: throw std::invalid_argument("Unknown page");',
        "} } };",
        "} // namespace puck::ui::picture",
    ]
    return "\n".join(code)


def rust():
    sizes, uses = catalog()
    keynames = [pascal(k) for k in KEYS]
    code = [
        "#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]",
        "#[repr(u32)]",
        "pub enum Key { #[default] " + ", ".join(keynames) + " }",
        "impl Key { pub fn read(n:i32)->Self{",
        "const KEYS:&[Key]=&[" + ",".join("Key::" + k for k in keynames) + "];",
        "KEYS.get(n as usize).copied().unwrap_or_default()} }",
        "#[derive(Clone,Copy,Debug,PartialEq,Eq)]",
        "#[repr(u32)]",
        "pub enum Kind {" + ", ".join(f"{k}={i}" for i, k in enumerate(PAGES, 1)) + "}",
        f"pub const MAX_LABELS:usize={max(a[1] for a in sizes.values())};",
        "impl Kind {pub fn check(id:u32,words:usize,labels:usize)->Option<Self>{match (id,words,labels){",
    ]
    for i, (page, (n, s)) in enumerate(sizes.items(), 1):
        code.append(f"({i},{n},{s})=>Some(Self::{page}),")
    code += ["_=>None,}}}", "impl<'a> Data<'a>{"]
    for name, (kind, n, pos) in uses.items():
        t = TYPES[kind]
        code.append(f"fn {name}(&self" + (",i:usize" if n > 1 else "") + f")->{t}{{")
        indices = {v[0] for v in pos.values()}
        if len(indices) == 1:
            base = str(next(iter(indices)))
        else:
            arms = ",".join(f"Kind::{k}=>{v[0]}" for k, v in pos.items())
            tail = ",_=>return Default::default()" if len(pos) != len(PAGES) else ""
            base = "match self.kind{" + arms + tail + "}"
            if n > 1:
                base = "(" + base + ")"
        size = len(PARTS.get(kind, "one").split())
        if n > 1:
            base += f"+i.min({n - 1})" + (f"*{size}" if size > 1 else "")
        code.append("let j:usize=" + base + ";")
        if kind in PARTS:
            items = ", ".join(f"self.word(j+{i})" if i else "self.word(j)" for i in range(size))
            code.append(f"{t}({items})")
        else:
            code.append(
                {
                    "int": "self.word(j)",
                    "ink": "self.word(j) as u32",
                    "bool": "self.word(j)!=0",
                    "key": "Key::read(self.word(j))",
                    "optional": "u32::try_from(self.word(j)).ok()",
                    "str": 'self.labels.get(j).copied().unwrap_or("")',
                }[kind]
            )
        code.append("}")
    code.append("}")
    return "\n".join(code)


if __name__ == "__main__":
    (Path(sys.argv[1]) / "pages.rs").write_bytes(rust().encode("ascii"))
