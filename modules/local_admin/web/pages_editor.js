/* exported pageFields */

// Select elements hold strings. Always save the matching firmware choice, including its arguments.
function actionId(item) {
    if (typeof item === "string") return item;
    if (item.action === "page.open") return "page.open:" + item.page;
    if (item.action === "scene.select") return "scene.select:" + item.scene;
    return item.ir ? JSON.stringify(item) : item.action;
}

// A position edits the draft directly. Starting with a device leaves the draft
// alone until the user chooses a destination. Both routes filter the same menu.
function homePicker(panel, { choices, devices }, caption) {
    const layout = document.createElement("div");
    layout.className = "homeLayout";
    const picker = document.createElement("div");
    picker.className = "buttonPicker pageGrid";
    picker.innerHTML = `
        <label>Device<select name="device"></select></label>
        <label>Action<select name="action"></select></label>
        <label><span></span><select name="target"></select></label>
        <label>Value<select name="level"></select></label>
        <label>Label<input name="caption" maxlength="16" autocomplete="off" /></label>
        <p role="status"></p>
        <label class="destination"><span></span><select name="position"></select></label>`;
    panel.append(layout, picker);
    const [device, action, target, level, position] = picker.querySelectorAll("select");
    const label = picker.querySelector("input");
    const clear = document.createElement("button");
    clear.type = "button";
    clear.className = "clear";
    clear.textContent = "Clear button";
    const status = picker.querySelector("p");
    const slots = ["top", "left", "center", "right", "bottom"];
    const buttons = new Map();
    const infrared = new Map();
    let home, selected;
    const transport = ["play/pause", "play", "pause", "previous", "next"];
    const names = {
        denon: devices.denon.name + (devices.denon.configured ? "" : " (unpaired)"),
        home_assistant: devices.home_assistant?.name,
        player: devices.player.name,
        local: "On puck",
        scenes: "Scene shortcuts",
        ir: "Saved IR",
    };
    const reasons = {
        "No data": "Waiting for receiver diagnostics",
        "LM off": "Loudness Management is off",
        "No LM": "Loudness Management unavailable",
        "No DRC": "Receiver did not report compression",
        "No Auto": "Auto is unavailable for DTS",
        PCM: "Unavailable for PCM audio",
        Mode: "Unavailable in this listening mode",
        Format: "Unavailable for this audio format",
    };

    function group(item) {
        if (item.ir) return "ir";
        if (item.device) return item.device;
        if (item === "mute") return "denon";
        if (transport.includes(item) || item.action?.startsWith("player.") || item.page === "keypad")
            return "player";
        return item.action === "scene.select" ? "scenes" : "local";
    }
    function valueId(item) {
        return item?.choose ? "choose" : item?.value;
    }
    function accepts(slot, item) {
        if (item.ir) return slot !== "center";
        if (item.target && !devices[item.device]?.[item.action]?.targets?.some((t) => t.id === item.target))
            return false;
        return choices.home[slot].some(
            (v) => v.device === item.device && actionId(v) === actionId(item) && valueId(v) === valueId(item),
        );
    }
    function title(item) {
        if (item.ir) return "IR | " + item.label;
        if (item.target)
            return item.label || (item.value ? item.target + " " + caption(item.value) : item.target);
        if (item.choose) return item.label || devices[item.device][item.action].chooseLabel;
        if (item.device) return item.label || caption(item.value);
        return caption(item);
    }
    function pickButton(slot) {
        const button = document.createElement("button");
        button.type = "button";
        button.className = slot || "browse";
        const heading = document.createElement("span");
        heading.textContent = slot ? caption(slot) : "By device";
        button.append(heading, document.createElement("b"));
        button.onclick = () => select(slot);
        layout.append(button);
        buttons.set(slot, button);
    }
    pickButton(null);
    slots.forEach(pickButton);
    layout.append(clear);

    function draw() {
        for (const [slot, button] of buttons) {
            button.setAttribute("aria-pressed", String(selected === slot));
            if (slot) {
                button.lastChild.textContent = title(home[slot]);
                button.title = caption(slot) + " | " + title(home[slot]);
            }
        }
    }
    function options(select, entries, value) {
        select.replaceChildren();
        for (const [id, name] of entries) select.add(new Option(name, id, false, id === value));
    }
    function menu() {
        const list = selected ? choices.home[selected] : Object.values(choices.home).flat();
        const items = list.filter((item) => item !== "none");
        if (selected !== "center") items.push(...infrared.values());
        return items;
    }
    function select(slot) {
        selected = slot;
        draw();
        const item = slot && home[slot] !== "none" ? home[slot] : null;
        const groups = new Set(menu().map(group));
        const entries = Object.entries(names).filter(([name]) => groups.has(name));
        if (slot && !item) entries.unshift(["", "Choose device"]);
        const initial = devices.denon.configured ? "denon" : "local";
        options(device, entries, item ? group(item) : slot ? "" : initial);
        actions(item);
        details();
    }
    function actions(item) {
        const choices = new Map();
        for (const entry of menu()) {
            if (group(entry) !== device.value) continue;
            const name = entry.device ? devices[entry.device]?.[entry.action]?.name : title(entry);
            choices.set(actionId(entry), name);
        }
        const preferred = device.value === "local" ? "page.open:settings" : "compression";
        options(action, choices, item ? actionId(item) : preferred);
        values(item);
    }
    function values(item) {
        const entries = menu().filter((v) => group(v) === device.value && actionId(v) === action.value);
        const levels = new Map();
        for (const entry of entries) {
            const id = valueId(entry);
            if (id) levels.set(id, entry.choose ? "Choose on tap" : caption(id));
        }
        const roles = devices[device.value]?.[action.value]?.targets || [];
        options(
            target,
            roles.map((t) => [t.id, t.label + " | " + t.id]),
            item?.target,
        );
        target.previousElementSibling.textContent = action.value === "activate_scene" ? "Scene" : "Accessory";
        target.parentElement.hidden = !roles.length;
        options(level, levels, valueId(item));
        label.value = item?.device ? item.label || "" : "";
        level.parentElement.hidden = !levels.size;
        label.parentElement.hidden = !levels.size && !roles.length;
        action.parentElement.hidden = !entries.length;
    }
    function binding() {
        const entry = menu().find(
            (v) =>
                group(v) === device.value &&
                actionId(v) === action.value &&
                (valueId(v) || "") === level.value,
        );
        if (!entry?.device) return entry;
        const result = { ...entry };
        if (target.value) result.target = target.value;
        if (label.value.trim()) result.label = label.value;
        return result;
    }
    const isExit = (item) => item.page === "scenes";
    const exit = (slot) => isExit(home[slot]) && slots.filter((s) => isExit(home[s])).length === 1;
    function destinations(item) {
        const entries = [["", "Choose a position"]];
        if (item) {
            for (const slot of slots) {
                if (slot === selected || !accepts(slot, item)) continue;
                if (selected && !accepts(selected, home[slot])) continue;
                if (!selected && exit(slot) && !isExit(item)) continue;
                entries.push([slot, caption(slot) + " | " + title(home[slot])]);
            }
        }
        position.previousElementSibling.textContent = selected ? "Move to" : "Bind to";
        position.parentElement.hidden = entries.length === 1;
        options(position, entries);
    }
    function details() {
        const item = binding();
        const info = devices[device.value]?.[action.value];
        const messages = [];
        const role = info?.targets?.find((t) => t.id === target.value);
        if (role && item?.action === "activate_scene") {
            messages.push("Activate " + role.label + " once per tap");
            if (!role.linked) messages.push("Check the link in Home Assistant setup");
        } else if (role) messages.push("Current | " + role.state);
        if (info?.current) messages.push("Current | " + info.current);
        const reason = item?.device ? info.blocked?.[level.value] : info?.blocked;
        if (reason) messages.push(reasons[reason] || reason);
        else if (item?.choose)
            messages.push("Tap to see supported values. Back leaves the setting unchanged.");
        if (device.value === "player") {
            const navigation = item?.page === "keypad" || item?.action?.startsWith("player.");
            messages.push("Follows the selected player");
            if (!(navigation ? devices.player.navigation : devices.player.playback))
                messages.push(navigation ? "No navigation available" : "Playback unavailable");
        }
        if (item?.ir) messages.push("IR preview only. No signal is sent");
        if (item?.action === "scene.select")
            messages.push("Linked to " + item.scene + " even if the picker order changes");

        if (item?.device) label.placeholder = title({ ...item, label: "" });
        const keepExit = selected && exit(selected);
        device.disabled = action.disabled = Boolean(keepExit);
        if (keepExit) messages.push("Move Scenes to keep an exit on the ring");
        clear.hidden = !selected || !item || keepExit;
        status.textContent = messages.join(". ");
        status.hidden = !messages.length;
        destinations(item);
    }
    function change(slot, item) {
        // Swap whole bindings, including custom labels and IR catalog identities.
        let previous = selected;
        if (previous === slot) previous = null;
        if (!previous && (isExit(item) || item.ir))
            previous = slots.find((s) => s !== slot && actionId(home[s]) === actionId(item));
        if (previous) home[previous] = home[slot];
        home[slot] = item;
        draw();
        panel.dispatchEvent(new Event("change", { bubbles: true }));
    }
    function update() {
        const item = binding();
        if (selected && item) change(selected, item);
        details();
    }
    device.onchange = () => {
        if (!device.options[0].value) device.remove(0);
        actions();
        update();
    };
    action.onchange = () => {
        values();
        update();
    };
    target.onchange = level.onchange = label.oninput = update;
    position.onchange = () => {
        const slot = position.value;
        if (!slot) return;
        change(slot, binding());
        select(slot);
    };
    clear.onclick = () => {
        change(selected, "none");
        select(selected);
    };
    return {
        fill(value) {
            home = { ...value.home };
            for (const slot of slots) {
                const item = home[slot];
                if (!item || !accepts(slot, item)) throw Error();
                if (item.ir) infrared.set(actionId(item), item);
            }
            select(null);
        },
        write(draft) {
            draft.home = { ...home };
        },
    };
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
    let sceneRegions;
    const names = {
        home: "Home",
        scenes: "Scenes",
        keypad: "Keypad",
        settings: "Settings",
        menus: "Menus",
        modes: "Modes",
    };
    const notes = {
        home: "Start with a device or a position. Moving a button swaps it with its destination.",
        scenes: "Numbered tiles follow list order. Fixed tiles keep the same scene when the list moves. Choosing an occupied scene swaps tiles.",
        modes: "These controls apply only in their own modes. The preview shows the main room pages.",
        keypad: "Back and Home control the player. Done leaves the keypad. Keyboard navigation works on Home too.",
        settings:
            "Choose a section to move it. Display options expand into the rows below. Keep at least one section and one display option. Unavailable features are skipped.",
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
    };
    function caption(value) {
        if (typeof value === "string" && Object.hasOwn(captions, value)) return captions[value];
        if (value.action === "page.open") return names[value.page];
        if (value.action === "page.back") return "Back on puck";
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
            if (group === "tiles") updateSplit();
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
    const home = homePicker(panels.home, data, caption);
    for (const slot of tileSlots) add("scenes", slot, "tiles");
    const tiles = bindings.filter((item) => item.group === "tiles");
    // Put the left column first. For two tiles in one column the top one goes on the left.
    const occupiedTiles = () =>
        ["top_left", "bottom_left", "top_right", "bottom_right"].filter((slot) =>
            tiles.some((tile) => tile.slot === slot && tile.select.value !== "none"),
        );
    const note = heading("scenes", "");
    note.setAttribute("role", "status");
    const split = document.createElement("button");
    const reset = document.createElement("button");
    split.type = reset.type = "button";
    split.textContent = "Split left / right";
    reset.textContent = "Reset angles";
    function updateSplit() {
        split.disabled = occupiedTiles().length !== 2;
        note.textContent = split.disabled
            ? "Set two tiles to Hidden to split the dial."
            : "Split the two assigned tiles into left and right halves.";
    }
    function setAngles(pair) {
        sceneRegions = arrangeTiles(sceneRegions, data.defaults.scenes.regions, pair);
        note.textContent = pair
            ? "Split applied to the draft. Preview the two halves."
            : "Factory angles restored in the draft.";
        panels.scenes.dispatchEvent(new Event("change", { bubbles: true }));
    }
    split.onclick = () => setAngles(occupiedTiles());
    reset.onclick = () => setAngles(null);
    panels.scenes.append(split, reset);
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
        resets: pageResets(data.defaults, caption),
        guide: "All layouts save together. Use Edit JSON for button positions and keyboard shortcuts.",
        jsonGuide:
            "Use pixels from the center and angles clockwise from 12. For [x, y], right and down are positive. Scene navigation bars take priority over tiles. Numbered tiles follow list order. Use scene.select for a fixed ID. Each tile needs a different scene. Shortcuts need mods, key and bind. Use Ctrl or Alt, optionally with Shift.",
        fill(value) {
            home.fill(value);
            sceneRegions = value.scenes.regions;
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
            updateSplit();
        },
        write(draft) {
            home.write(draft);
            if (sceneRegions) draft.scenes.regions = sceneRegions;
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
            return "The puck rejected these pages. Check scene IDs, repeated tiles, exits, overlapping regions, duplicate shortcuts and JSON. Saved buttons are unchanged.";
        },
    };
}
