/* global actionId */
/* exported ringPicker */

// A position edits the draft directly. Starting with a device leaves the draft
// alone until the user chooses a destination. Both routes filter the same menu.
function ringPicker(panel, { choices, devices, pages, labels }, caption, page) {
    const favorites = page === "favorites";
    const allowed = { ...choices.home };
    if (favorites) {
        for (const key of ["top", "right", "bottom", "left"])
            allowed[key] = allowed[key].filter((item) => item.page !== "favorites");
        allowed.center = choices.favorites.center;
    }
    const scope = document.createElement("label");
    scope.textContent = "Home for";
    const scene = document.createElement("select");
    scene.name = "home.scene";
    scene.add(new Option("Default", ""));
    for (const { id, label } of labels) scene.add(new Option(label + " | " + id, id));
    scope.append(scene);
    const restore = document.createElement("button");
    restore.type = "button";
    const launcher = document.createElement("label");
    launcher.textContent = "Full remote";
    const remote = document.createElement("select");
    remote.name = "home.full_remote";
    launcher.append(remote);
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
    const heading = document.createElement("label");
    heading.textContent = "Title";
    const titleInput = document.createElement("input");
    titleInput.maxLength = 28;
    heading.append(titleInput);
    if (favorites) panel.append(heading, layout, picker);
    else panel.append(scope, layout, restore, picker, launcher);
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
    // Edit an effective view, but save only the positions explicitly set for this scene.
    let base, overrides, home, selected;
    function assign(slot, item) {
        if (!scene.value) {
            base[slot] = item;
            return;
        }
        const patch = overrides.get(scene.value) || {};
        if (item === undefined) delete patch[slot];
        else patch[slot] = item;
        if (Object.keys(patch).length) overrides.set(scene.value, patch);
        else overrides.delete(scene.value);
        home[slot] = item ?? base[slot];
    }
    const transport = ["play/pause", "play", "pause", "previous", "next"];
    const names = {
        denon: devices.denon.name + (devices.denon.configured ? "" : " (unpaired)"),
        home_assistant: devices.home_assistant?.name,
        player: devices.player.name,
        local: "On puck",
        scenes: "Scene shortcuts",
        ir: "Saved IR",
    };
    // Keep display names and the current assignment out of the saved reference.
    const keyInfo = new Map();
    const keys = new Map();
    for (const [role, items] of Object.entries(devices.handsets || {})) {
        names["keys:" + role] = pages.handsets.roles[role].label + " keys";
        for (const info of items) {
            const item = { action: "handset.press", role, button: info.button };
            keys.set(actionId(item), item);
            keyInfo.set(actionId(item), info);
        }
    }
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
        if (item.action === "handset.press") return "keys:" + item.role;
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
        if (item.ir || item.action === "handset.press") return slot !== "center";
        if (item.target && !devices[item.device]?.[item.action]?.targets?.some((t) => t.id === item.target))
            return false;
        return allowed[slot].some(
            (v) => v.device === item.device && actionId(v) === actionId(item) && valueId(v) === valueId(item),
        );
    }
    function title(item) {
        if (item.action === "handset.press")
            return pages.handsets.roles[item.role].label + " / " + item.button;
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
        button.disabled = favorites && slot === "center";
        button.onclick = () => select(slot);
        layout.append(button);
        buttons.set(slot, button);
    }
    pickButton(null);
    slots.forEach(pickButton);
    layout.append(clear);

    function draw() {
        const patch = overrides.get(scene.value);
        restore.hidden = !patch || (selected && !patch[selected]);
        restore.textContent = selected ? "Use default for " + caption(selected) : "Use default Home";
        for (const [slot, button] of buttons) {
            button.setAttribute("aria-pressed", String(selected === slot));
            if (slot) {
                button.firstChild.textContent = caption(slot) + (patch?.[slot] ? " *" : "");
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
        const list = selected ? allowed[selected] : slots.flatMap((slot) => allowed[slot]);
        const items = list.filter((item) => item !== "none" && item.action !== "page.back");
        if (selected !== "center") {
            items.push(...infrared.values(), ...keys.values());
            const saved = home[selected];
            if (saved?.action === "handset.press" && !keys.has(actionId(saved))) items.push(saved);
        }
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
            const key = keyInfo.get(actionId(entry));
            choices.set(actionId(entry), key ? key.label + " | " + key.assignment : name);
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
    const isExit = (item) => !favorites && item.page === "scenes";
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
            const player = devices.player;
            const navigation = item?.action?.startsWith("player.");
            const key = navigation ? item.action.slice("player.".length) : item;
            let available = navigation ? player.navigation : player.playback;
            if (item?.page === "keypad") available = player.navigation;
            else if (player.keys) available = player.keys.includes(key);
            messages.push("Follows the selected player");
            if (!available) messages.push("Unavailable on the current player");
        }
        if (item?.ir) messages.push("IR preview only. No signal is sent");
        if (item?.action === "handset.press") {
            const key = keyInfo.get(actionId(item));
            messages.push(
                key
                    ? "Follows " + item.role + " / " + item.button + " | " + key.assignment
                    : "Key missing, hidden or disabled. Check Remote layouts.",
            );
        }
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
        if (previous) assign(previous, home[slot]);
        assign(slot, item);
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
    function showHome() {
        const patch = overrides.get(scene.value);
        home = scene.value ? { ...base, ...patch } : base;
        if (favorites) {
            titleInput.value = home.captions.title;
            select(null);
            return;
        }
        const entries = allowed.full_remote.map((v) => [actionId(v), caption(v)]);
        if (scene.value) entries.unshift(["inherit", "Default | " + caption(base.full_remote)]);
        options(remote, entries, scene.value && !patch?.full_remote ? "inherit" : actionId(home.full_remote));
        select(null);
    }
    scene.onchange = showHome;
    remote.onchange = () => {
        assign(
            "full_remote",
            allowed.full_remote.find((v) => actionId(v) === remote.value),
        );
        draw();
    };
    restore.onclick = () => {
        if (selected) assign(selected, undefined);
        else overrides.delete(scene.value);
        showHome();
        panel.dispatchEvent(new Event("change", { bubbles: true }));
    };
    return {
        fill(value) {
            const { by_scene: patches = {}, ...shared } = value[page];
            base = shared;
            overrides = new Map();
            for (const [id, patch] of Object.entries(patches)) {
                if (!labels.some((s) => s.id === id)) throw Error();
                overrides.set(id, { ...patch });
            }
            infrared.clear();
            for (const layout of [base, ...overrides.values()]) {
                for (const slot of favorites ? slots : [...slots, "full_remote"]) {
                    if (layout !== base && !Object.hasOwn(layout, slot)) continue;
                    const item = layout[slot];
                    if (!item || !accepts(slot, item)) throw Error();
                    if (item.ir) infrared.set(actionId(item), item);
                    if (item.action === "handset.press")
                        names[group(item)] = pages.handsets.roles[item.role].label + " keys";
                }
            }
            showHome();
        },
        previewPage() {
            return overrides.has(scene.value) ? "Home / " + scene.value : "Home";
        },
        write(draft) {
            draft[page] = { ...base };
            if (favorites) draft[page].captions = { ...base.captions, title: titleInput.value };
            else if (overrides.size) draft.home.by_scene = Object.fromEntries(overrides);
        },
    };
}
