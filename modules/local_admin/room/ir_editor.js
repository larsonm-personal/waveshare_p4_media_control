/* global el, show, write, api */
/* exported setupIrEditor */
"use strict";

// The editor owns only a draft IR route. Reading names never selects or sends a key.
function setupIrEditor(changed, reselect) {
    const destination = el("irDestination");
    const manual = el("manualEmitter");
    const group = el("irGroup");
    const command = el("irCommand");
    const devices = el("irDevices");
    const keys = el("irKeys");
    const find = el("findEmitters");
    const load = el("readIrKeys");
    let route, button, targets, catalog, discovery, lookup;

    let recorder, role;
    const drafts = new WeakMap();
    const recording = () => Boolean(recorder && route?.destination === recorder.destination);

    function showRecordings() {
        const saved = route.commands[button] ?? "";
        const available = recorder.buttons.filter((b) => b.role === role);
        keys.replaceChildren(new Option("No IR command", ""));
        for (const b of available) keys.add(new Option(b.label, b.token));
        if (saved && !available.some((b) => b.token === saved))
            keys.add(new Option("Unavailable - clear this assignment", saved));
        keys.value = saved;
        keys.disabled = command.disabled && !saved;
        if (command.disabled && saved) {
            for (const option of keys.options)
                if (option.value && option.value !== saved) option.disabled = true;
        }
        write(
            "irKeyHint",
            available.length
                ? "Practice only. Use IR only, a learned IR key, or IP first for a matching Info action."
                : "No worked Info tests for this appliance. Use IR practice first.",
        );
    }

    function showDestination() {
        const saved = route.destination;
        destination.replaceChildren(new Option("Choose a transmitter", ""));
        for (const [id, row] of Object.entries(targets ?? {})) {
            const suffix = row.unavailable ? " (offline)" : "";
            destination.add(new Option(row.label + " - " + id + suffix, id));
        }
        if (recorder) destination.add(new Option("Practice recorder", recorder.destination));
        destination.add(new Option("Enter entity ID", "manual"));
        const custom = Boolean(saved && !recording() && !Object.hasOwn(targets ?? {}, saved));
        destination.value = custom ? "manual" : saved;
        manual.value = custom ? saved : "";
        show("manualEmitter", custom);
    }

    async function discover() {
        discovery = new AbortController();
        const { signal } = discovery;
        find.disabled = true;
        show("emitterHint", true);
        write("emitterHint", "Reading Home Assistant...");
        try {
            const found = await api("ir-destinations", {}, signal);
            if (signal.aborted) return;
            targets = found;
            if (recording()) return;
            show("emitterHint", !catalog);
            if (route && document.activeElement !== manual) showDestination();
            write(
                "emitterHint",
                Object.keys(found).length
                    ? "Choose a remote with IR. ESPHome emitters need puck_ir."
                    : "No IR destinations found. Enter an entity ID or check Home Assistant.",
            );
        } catch (error) {
            if (!signal.aborted) write("emitterHint", error.message);
        } finally {
            if (!signal.aborted) find.disabled = false;
        }
    }

    function options(select, names, saved, empty) {
        select.replaceChildren(new Option(empty, ""));
        if (saved && !names.includes(saved)) select.add(new Option(saved + " (not listed)", saved));
        for (const name of names) select.add(new Option(name, name));
        select.value = saved;
    }

    function showKeys() {
        if (recording()) {
            showRecordings();
            return;
        }
        if (!catalog) return;
        const listed = Object.hasOwn(catalog.devices, route.device);
        const names = listed ? catalog.devices[route.device] : [];
        let hint = "Home Assistant " + catalog.ha_version + " - ";
        if (catalog.unavailable) hint += "Emitter offline. ";
        if (!Object.keys(catalog.devices).length) hint += "No devices in this key file.";
        else if (!listed) hint += "Choose a listed device.";
        else {
            hint += names.length + (names.length === 1 ? " key" : " keys") + " for " + route.device + ".";
            const missing = Object.values(route.commands).filter((name) => !names.includes(name));
            if (missing.length === 1) hint += ' Missing command "' + missing[0] + '".';
            else if (missing.length) hint += " Missing commands for " + missing.length + " buttons.";
        }
        write("irKeyHint", hint);
        options(keys, names, command.value, command.disabled ? command.placeholder : "No IR command");
    }

    function showNames(list) {
        catalog = list;
        show("findEmitters", !recording());
        if (recording()) {
            for (const id of ["irGroupRow", "irDevicesRow", "irCommandRow", "emitterHint"]) show(id, false);
            show("irKeysRow", true);
            showRecordings();
            return;
        }
        show("emitterHint", !list);
        show("irGroupRow", !list);
        show("irDevicesRow", list);
        show("irCommandRow", route && !list);
        show("irKeysRow", list);
        write("readIrKeys", list ? "Type names" : "Read IR keys");
        if (list) {
            options(devices, Object.keys(list.devices), route.device, "Choose a device");
            showKeys();
        } else {
            devices.replaceChildren();
            keys.replaceChildren();
            write("irKeyHint", "");
        }
    }

    function resetList() {
        lookup?.abort();
        load.disabled = false;
        show("readIrKeys", route?.destination.startsWith("infrared."));
        showNames(null);
    }

    load.onclick = async () => {
        if (catalog) {
            resetList();
            return;
        }
        lookup = new AbortController();
        const { signal } = lookup;
        load.disabled = true;
        write("irKeyHint", "Reading installed IR keys...");
        try {
            const list = await api("ir-commands", { entity_id: route.destination }, signal);
            if (!signal.aborted) showNames(list);
        } catch (error) {
            if (!signal.aborted) write("irKeyHint", error.message);
        } finally {
            if (!signal.aborted) load.disabled = false;
        }
    };

    find.onclick = discover;
    destination.onchange = () => {
        const custom = destination.value === "manual";
        show("manualEmitter", custom);
        const next = custom ? manual.value.trim() : destination.value;
        if (recorder && recording() !== (!custom && next === recorder.destination)) {
            // Never transplant a recording token into an HA command, or a
            // learned command into the recorder. Keep both drafts for undo.
            const old = drafts.get(route);
            drafts.set(route, { device: route.device, commands: route.commands });
            Object.assign(route, old ?? { device: role, commands: {} });
            group.value = route.device;
        }
        route.destination = custom && next === recorder?.destination ? "" : next;
        resetList();
        changed();
        if (recorder) reselect();
        if (custom) manual.focus();
    };
    manual.oninput = () => {
        route.destination = manual.value.trim() === recorder?.destination ? "" : manual.value.trim();
        resetList();
        changed();
    };
    group.oninput = () => {
        route.device = group.value.trim();
        changed();
    };
    devices.onchange = () => {
        route.device = group.value = devices.value;
        showKeys();
        changed();
    };
    function assign(name) {
        if (name) route.commands[button] = name;
        else delete route.commands[button];
        showKeys();
        changed();
    }
    command.oninput = () => assign(command.value.trim());
    keys.onchange = () => {
        command.value = keys.value;
        assign(keys.value);
    };

    function edit(next, practice, appliance) {
        recorder = ["tv", "shield"].includes(appliance) ? practice : null;
        role = appliance;
        route = next;
        resetList();
        show("remoteIr", route);
        if (!route) return;
        group.value = route.device;
        showDestination();
        if (!recording() && !targets && !find.disabled) void discover();
    }

    function select(id, blocked, reason = "IR unavailable for this key") {
        button = id;
        command.value = route?.commands[id] ?? "";
        keys.disabled = command.disabled = blocked;
        command.placeholder = blocked ? reason : "Leave blank to skip IR";
        showKeys();
    }

    function clear() {
        discovery?.abort();
        find.disabled = false;
        targets = null;
        edit(null);
        destination.replaceChildren();
        manual.value = group.value = command.value = "";
        write("emitterHint", "");
    }

    return { edit, select, clear, recording };
}
