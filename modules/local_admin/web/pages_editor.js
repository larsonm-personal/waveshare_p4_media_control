/* global ringPicker */
/* exported pageFields */

// Select elements hold strings. Always save the matching firmware choice, including its arguments.
function actionId(item) {
    if (typeof item === "string") return item;
    if (item.action === "handset.press") return "handset.press:" + item.role + ":" + item.button;
    if (item.action === "handset.open") return "handset.open:" + item.role;
    if (item.action === "page.open") return "page.open:" + item.page;
    if (item.action === "scene.select") return "scene.select:" + item.scene;
    return item.ir ? JSON.stringify(item) : item.action;
}

function pageResets(defaults, caption) {
    // The USB menu files are separate too. Match the source even if the draft reordered them.
    const resets = new Map();
    for (const [name, page] of Object.entries(defaults)) {
        if (name !== "menus") resets.set(caption(name), (draft) => ({ ...draft, [name]: page }));
    }
    for (const menu of defaults.menus) {
        resets.set(caption(menu.source) + " menu", (draft) => ({
            ...draft,
            menus: draft.menus.map((item) => (item.source === menu.source ? menu : item)),
        }));
    }
    return resets;
}

const numberedTile = /^select scene ([1-4])$/;

function swapAssignment(item, bindings, labels) {
    // Fixed and numbered tiles can refer to the same scene. Compare the current
    // targets, but move the original binding so it keeps its behavior on reorder.
    function target(value) {
        const number = numberedTile.exec(value);
        const scene = number && labels[Number(number[1]) - 1];
        return scene ? "scene.select:" + scene.id : value;
    }
    const { group, select } = item;
    if (group && select.value !== "none") {
        const key = target(select.value);
        const other = bindings.find((b) => b !== item && b.group === group && target(b.select.value) === key);
        if (other) other.select.value = other.previous = item.previous;
    }
    item.previous = select.value;
}

// Presets edit only the ordinary angle pairs. Keep radii, bars and bindings intact.
const tileSlots = ["top_left", "top_right", "bottom_left", "bottom_right"];
function arrangeTiles(regions, defaults, pair) {
    const result = { ...regions };
    const slots = pair || tileSlots;
    for (const [index, slot] of slots.entries()) {
        const angle = pair ? (index === 0 ? [180, 0] : [0, 180]) : defaults[slot].angle;
        result[slot] = { ...result[slot], angle };
    }
    return result;
}

function timeoutFields(panel, defaults, showSettings) {
    const fields = [
        ["screen_seconds", "Screen off (seconds)", 3600],
        ["sleep_minutes", "Deep sleep (minutes)", 1440],
    ].map(([key, title, max]) => {
        const label = document.createElement("label"),
            input = document.createElement("input");
        input.name = "settings." + key;
        input.required = true;
        input.oninvalid = showSettings;
        input.oninput = () => {
            let previous = 0;
            for (const part of input.value.split(",")) {
                const value = Number(part);
                if (!/^\s*\d+\s*$/.test(part) || value <= previous || value > max) {
                    input.setCustomValidity(
                        "Use increasing whole numbers from 1 to " + max + ", separated by commas.",
                    );
                    return;
                }
                previous = value;
            }
            input.setCustomValidity("");
        };
        label.append(title, input);
        panel.append(label);
        return { key, input };
    });
    return {
        fill(settings) {
            for (const { key, input } of fields) {
                input.value = (settings[key] ?? defaults[key]).join(", ");
                input.oninput();
            }
        },
        write(settings) {
            for (const { key, input } of fields) settings[key] = input.value.split(",").map(Number);
        },
    };
}

function networkFields(panel) {
    const fields = ["Title", "Back label", "Back X", "Back Y", "Width", "Height"].map((name, i) => {
        const label = document.createElement("label");
        label.textContent = name;
        const input = document.createElement("input");
        if (i < 2) input.maxLength = 28;
        else input.type = "number";
        label.append(input);
        panel.append(label);
        return input;
    });
    return {
        fill({ captions, regions }) {
            const { center, size } = regions.back;
            [captions.title, captions.back, ...center, ...size].forEach((v, i) => (fields[i].value = v));
        },
        write({ captions, regions }) {
            captions.title = fields[0].value;
            captions.back = fields[1].value;
            regions.back.center = [fields[2].valueAsNumber, fields[3].valueAsNumber];
            regions.back.size = [fields[4].valueAsNumber, fields[5].valueAsNumber];
        },
    };
}

// Positions define the visual layout. The firmware supplies every action and scene name.
function pageFields(root, data) {
    const { choices, labels } = data;
    const tabs = document.createElement("div"),
        body = document.createElement("div");
    tabs.className = "pageTabs";
    tabs.setAttribute("role", "group");
    tabs.setAttribute("aria-label", "Choose a dial page");
    root.replaceChildren(tabs, body);
    const panels = {},
        buttons = {},
        bindings = [];
    const layouts = {};
    const names = {
        home: "Home",
        favorites: "Favorites",
        scenes: "Scenes",
        handsets: "Handsets",
        keypad: "Keypad",
        settings: "Settings",
        network: "Network",
        menus: "Menus",
        modes: "Modes",
    };
    const notes = {
        home: "Choose a scene to change just its buttons. A * marks an override. Moving a button swaps it with its destination.",
        favorites:
            "Choose four controls. The center always goes back. To open this page, bind On puck > Favorites on Home or use a keyboard shortcut.",
        scenes: "Numbered tiles follow list order. Fixed tiles keep the same scene when the list moves. Choosing an occupied scene swaps tiles.",
        handsets:
            "Choose the remote for each tile. Labels and icons move with the role. Set up equipment in Remote layouts.",
        modes: "These controls apply only in their own modes. The preview shows the main room pages.",
        keypad: "Back and Home control the player. Done leaves the keypad. Keyboard navigation works on Home too.",
        settings:
            "Choose a section to move it. Display options expand into the rows below. Keep at least one section and one display option. Unavailable features are skipped.",
        network:
            "Back returns to Settings. Positions are in pixels from the center. Use Edit JSON for signal bars and other readouts.",
        menus: "Choose what a tap does in each list. Back goes up one level. Close leaves the whole menu.",
    };
    function show(page) {
        for (const name of Object.keys(panels)) {
            panels[name].hidden = name !== page;
            buttons[name].setAttribute("aria-pressed", String(name === page));
        }
    }
    const captions = {
        "display.rows": "Display options",
        "switches.open": "Switches",
        "shortcuts.open": "Shortcuts",
        "pairing.open": "Pair equipment",
        "network.open": "Network info",
        "ir.open": "IR remotes",
        "display.save": "Save display",
        "defaults.review": "Review defaults",
        "menu.select": "Select item",
        "menu.back": "Back",
        "menu.close": "Close",
        ir: "IR remotes",
        pairing: "Pair equipment",
        compression: "Denon compression",
        handset: "Viewer",
    };
    function caption(value) {
        if (typeof value === "string" && Object.hasOwn(captions, value)) return captions[value];
        if (value.action === "page.open")
            return value.page === "handsets" ? "Open picker" : names[value.page];
        if (value.action === "handset.open") return "Open " + data.pages.handsets.roles[value.role].label;
        if (value.action === "page.back") return "Back on puck";
        if (value.action === "handset.zoom") return "Cycle zoom";
        if (value.action === "player.home") return "Player Home";
        if (value.action === "player.back") return "Player Back";
        if (value.action?.startsWith("player.")) return caption(value.action.slice(7));
        if (value.action === "scene.select")
            return labels.find((s) => s.id === value.scene)?.label || value.scene;
        const scene = numberedTile.exec(value);
        if (scene) return scene[1] + " | " + (labels[Number(scene[1]) - 1]?.label || "Unassigned");
        if (value === "none") return "Hidden";
        return value[0].toUpperCase() + value.slice(1).replaceAll("_", " ");
    }
    function requireScreenOff() {
        for (const { page, select } of bindings) {
            if (page === "receiver")
                select.querySelector('option[value="none"]').disabled = select.value === "screen off";
        }
    }
    function heading(panel, title) {
        const line = document.createElement("p");
        line.textContent = title;
        panels[panel].append(line);
        return line;
    }
    function add(page, slot, group, row, panel = page, source) {
        const label = document.createElement("label"),
            select = document.createElement("select");
        const isRow = row !== undefined;
        label.className = slot;
        label.textContent = isRow
            ? (slot === "rows" ? "Row " : "Section ") + (row + 1)
            : slot === "active"
              ? "Playing"
              : caption(slot);
        select.name = [page, source, slot, row].filter((key) => key !== undefined).join(".");
        for (const action of choices[page][slot]) {
            const fixed = group === "tiles" && action.action === "scene.select";
            const text = source && action === "none" ? "View only" : caption(action);
            select.add(
                new Option(fixed ? "Fixed | " + text + " (" + action.scene + ")" : text, actionId(action)),
            );
        }
        if (isRow) select.add(new Option("Hidden", "none"));
        label.append(select);
        panels[panel].append(label);
        const item = { page, slot, row, select, group, source };
        select.onchange = () => {
            swapAssignment(item, bindings, labels);
            if (page === "receiver") requireScreenOff();
            if (layouts[page]) layouts[page].updateSplit();
        };
        bindings.push(item);
    }
    for (const [page, title] of Object.entries(names)) {
        const button = (buttons[page] = document.createElement("button"));
        button.type = "button";
        button.textContent = title;
        button.onclick = () => show(page);
        tabs.append(button);
        const panel = (panels[page] = document.createElement("div"));
        panel.className = "pageGrid " + page;
        const note = document.createElement("p");
        note.textContent = notes[page];
        panel.append(note);
        body.append(panel);
    }
    const home = ringPicker(panels.home, data, caption, "home");
    const favorites = ringPicker(panels.favorites, data, caption, "favorites");
    const network = networkFields(panels.network);
    function tileLayout(page, group) {
        for (const slot of tileSlots) add(page, slot, group);
        const tiles = bindings.filter((item) => item.group === group);
        // For two tiles in one column the top one goes on the left.
        const occupied = () =>
            ["top_left", "bottom_left", "top_right", "bottom_right"].filter((slot) =>
                tiles.some((tile) => tile.slot === slot && tile.select.value !== "none"),
            );
        const note = heading(page, "");
        note.setAttribute("role", "status");
        const split = document.createElement("button");
        const reset = document.createElement("button");
        split.type = reset.type = "button";
        split.textContent = "Split left / right";
        reset.textContent = "Reset angles";
        const layout = {
            regions: null,
            updateSplit() {
                split.disabled = occupied().length !== 2;
                note.textContent = split.disabled
                    ? "Set two tiles to Hidden to split the dial."
                    : "Split the two assigned tiles into left and right halves.";
            },
        };
        function setAngles(pair) {
            layout.regions = arrangeTiles(layout.regions, data.defaults[page].regions, pair);
            note.textContent = pair
                ? "Split applied to the draft. Preview the two halves."
                : "Factory angles restored in the draft.";
            panels[page].dispatchEvent(new Event("change", { bubbles: true }));
        }
        split.onclick = () => setAngles(occupied());
        reset.onclick = () => setAngles(null);
        panels[page].append(split, reset);
        return layout;
    }
    layouts.scenes = tileLayout("scenes", "tiles");
    layouts.handsets = tileLayout("handsets", "handsets");
    heading("handsets", "Viewer buttons");
    for (const slot of ["left", "right"]) add("handset", slot, "viewer", undefined, "handsets");
    for (const slot of ["top", "bottom"]) add("scenes", slot, "links");
    add("scenes", "center", "off");
    add("scenes", "retry", "retry");
    add("scenes", "cancel", "cancel");
    for (const slot of [
        "top_left",
        "up",
        "top_right",
        "left",
        "center",
        "right",
        "bottom_left",
        "down",
        "bottom_right",
    ])
        add("keypad", slot, "pad");
    add("keypad", "done", "exit");
    add("keypad", "transport", "transport");
    add("keypad", "keyboard", "keyboard");
    choices.settings.sections.forEach((_, index) => add("settings", "sections", "sections", index));
    add("settings", "bottom", "return");
    heading("settings", "Display options");
    choices.settings.rows.forEach((_, index) => add("settings", "rows", "rows", index));
    heading("settings", "Timer choices");
    heading(
        "settings",
        "List times in increasing order, separated by commas. Set active times on the dial or in display.jsonc.",
    );
    const timers = timeoutFields(panels.settings, data.defaults.settings, () => show("settings"));
    for (const source of choices.menus.source) {
        heading("menus", caption(source));
        for (const slot of ["row", "back"]) add("menus", slot, null, undefined, "menus", source);
    }
    for (const [page, title, names] of [
        ["receiver", "Receiver only", ["top", "right", "bottom", "left"]],
        ["remote", "Bluetooth remote", ["top", "left", "right", "active"]],
        ["step", "Single step rehearsal", ["arm"]],
        ["observer", "Read-only display", ["bottom"]],
    ]) {
        heading("modes", title);
        for (const slot of names) add(page, slot, page, undefined, "modes");
    }
    show("home");

    function target(value, page, source) {
        return source ? value.menus.find((menu) => menu.source === source) : value[page];
    }
    return {
        title: "Buttons",
        previewPage: home.previewPage,
        resets: pageResets(data.defaults, caption),
        guide: "All layouts save together. Use Edit JSON for button positions and keyboard shortcuts.",
        jsonGuide:
            "Use pixels from the center and angles clockwise from 12. For [x, y], right and down are positive. Scene navigation bars take priority over tiles. Numbered tiles follow list order. Use scene.select for a fixed ID. Each tile needs a different scene. Shortcuts need mods, key and bind. Use Ctrl or Alt, optionally with Shift.",
        fill(value) {
            home.fill(value);
            favorites.fill(value);
            network.fill(value.network);
            timers.fill(value.settings);
            for (const [page, layout] of Object.entries(layouts)) layout.regions = value[page].regions;
            for (const slot of ["rows", "sections"]) {
                const values = value.settings[slot];
                if (!Array.isArray(values) || values.length > choices.settings[slot].length) throw Error();
            }
            for (const item of bindings) {
                const { page, slot, row, select, source } = item;
                const field = target(value, page, source)[slot];
                let action = row === undefined ? field : (field[row] ?? "none");
                if (slot === "keyboard") action ??= "follow player";
                select.value = actionId(action);
                if (!select.value) throw Error();
                item.previous = select.value;
            }
            requireScreenOff();
            for (const layout of Object.values(layouts)) layout.updateSplit();
        },
        write(draft) {
            home.write(draft);
            favorites.write(draft);
            network.write(draft.network);
            timers.write(draft.settings);
            for (const [page, layout] of Object.entries(layouts)) draft[page].regions = layout.regions;
            draft.settings.rows = [];
            draft.settings.sections = [];
            for (const { page, slot, row, select, source } of bindings) {
                const value = select.value;
                if (row !== undefined) {
                    if (value !== "none") draft.settings[slot].push(value);
                } else
                    target(draft, page, source)[slot] = choices[page][slot].find(
                        (option) => actionId(option) === value,
                    );
            }
        },
        problem() {
            return "The puck rejected these pages. Check scene IDs, repeated scenes or remotes, exits, overlapping regions, timer choices, duplicate shortcuts and JSON. Saved buttons are unchanged.";
        },
    };
}
