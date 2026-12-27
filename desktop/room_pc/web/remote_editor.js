/* global el, show, write, withSetup, action, api, display, report, RemoteFace */
/* exported setupRemoteEditor */
"use strict";

function setupRemoteEditor() {
    const dialog = el("remoteDialog");
    const role = el("remoteRole");
    const handset = el("remoteProfile");
    const face = el("remoteFace");
    const button = el("remoteButton");
    const binding = el("remoteBinding");
    const viewport = el("remoteScroll");
    const mode = el("remoteMode");
    const destination = el("irDestination");
    const manual = el("manualEmitter");
    const group = el("irGroup");
    const command = el("irCommand");
    let library, draft, regions, targets;

    function ir() {
        return (draft[role.value].ir ??= { destination: "", device: role.value, commands: {} });
    }

    function showDestination() {
        const saved = ir().destination;
        destination.replaceChildren(new Option("Choose a transmitter", ""));
        for (const [id, row] of Object.entries(targets ?? {})) {
            const suffix = row.unavailable ? " (offline)" : "";
            destination.add(new Option(row.label + " - " + id + suffix, id));
        }
        destination.add(new Option("Enter entity ID", "manual"));
        const custom = Boolean(saved && !Object.hasOwn(targets ?? {}, saved));
        destination.value = custom ? "manual" : saved;
        manual.value = custom ? saved : "";
        show("manualEmitter", custom);
    }

    async function discover() {
        const current = library;
        const find = el("findEmitters");
        find.disabled = true;
        write("emitterHint", "Reading Home Assistant...");
        try {
            const found = await api("ir-destinations", {});
            if (!current || current !== library) return;
            targets = found;
            if (draft[role.value]?.ir) showDestination();
            write(
                "emitterHint",
                Object.keys(found).length
                    ? "Choose a remote with IR. ESPHome emitters need puck_ir."
                    : "No IR destinations found. Enter an entity ID or check Home Assistant.",
            );
        } catch (error) {
            if (current === library) write("emitterHint", error.message);
        } finally {
            find.disabled = false;
        }
    }

    function showRoute() {
        const enabled = mode.value !== "ip_only";
        show("remoteIr", enabled);
        show("irCommandRow", enabled);
        if (!enabled) return;
        group.value = ir().device;
        showDestination();
        if (!targets && !el("findEmitters").disabled) void discover();
    }

    mode.onchange = () => {
        const choice = draft[role.value];
        choice.mode = mode.value;
        if (mode.value === "ip_only" && choice.ir && (!choice.ir.destination || !choice.ir.device))
            delete choice.ir;
        showRoute();
        selectButton(button.selectedIndex, false);
    };
    el("findEmitters").onclick = discover;
    destination.onchange = () => {
        const custom = destination.value === "manual";
        show("manualEmitter", custom);
        ir().destination = custom ? manual.value.trim() : destination.value;
        if (custom) manual.focus();
    };
    manual.oninput = () => {
        ir().destination = manual.value.trim();
    };
    group.oninput = () => {
        ir().device = group.value.trim();
    };
    command.oninput = () => {
        const keys = ir().commands;
        if (command.value.trim()) keys[button.value] = command.value.trim();
        else delete keys[button.value];
    };

    // The editor only offers named intents on this device, never raw transport strings.
    function label(key) {
        if (key.action?.action === "remote.ir") return "Learned IR key";
        return key.action?.key?.replaceAll("_", " ") ?? key.action?.value ?? key.unavailable;
    }

    function describe(key) {
        const reason = key?.unavailable;
        show("remoteReason", Boolean(reason));
        write("remoteReason", reason ?? "");
    }

    function selectButton(index, center) {
        const profile = library.profiles[handset.value];
        const key = profile.buttons[index];
        button.selectedIndex = index;
        const selected = draft[role.value].overrides?.[key.id];
        describe(selected ?? key);
        command.value = draft[role.value].ir?.commands[key.id] ?? "";
        const effective = selected ?? key;
        const protectedKey =
            /^(power|tv_power|volume_up|volume_down|mute|tv_louder|tv_quieter|quick_[1-4])$/.test(key.id);
        command.disabled = Boolean(
            protectedKey ||
            effective.unavailable ||
            effective.action?.action === "receiver.input" ||
            ["volume_up", "volume_down", "mute"].includes(effective.action?.key),
        );
        command.placeholder = command.disabled ? "IR unavailable for this key" : "Leave blank to skip IR";
        binding.replaceChildren(
            new Option(key.action ? "Original - " + label(key) : "Original - unassigned", ""),
        );
        binding.add(new Option("Disable this key", "off"));
        const actions = new Map();
        if (mode.value !== "ip_only" && key.unavailable && !protectedKey)
            actions.set(JSON.stringify({ action: "remote.ir" }), "Learned IR key");
        for (const item of profile.buttons) {
            if (item.action) actions.set(JSON.stringify(item.action), label(item));
        }
        if (selected?.action) actions.set(JSON.stringify(selected.action), label(selected));
        for (const [value, text] of actions) binding.add(new Option(text, value));
        binding.value = selected?.action ? JSON.stringify(selected.action) : selected ? "off" : "";
        const region = regions[index];
        RemoteFace.select(face, region);
        if (center) {
            const target = region.getBoundingClientRect();
            const box = viewport.getBoundingClientRect();
            viewport.scrollTop += target.top - box.top + (target.height - box.height) / 2;
        }
    }

    function draw() {
        const p = library.profiles[handset.value];
        show("remoteMap", Boolean(p));
        show("remoteRouting", Boolean(p));
        if (!p) {
            describe(null);
            return;
        }
        mode.value = draft[role.value].mode ?? "ip_only";
        showRoute();
        RemoteFace.draw(face, p);
        button.replaceChildren();
        regions = p.buttons.map((key, i) => {
            button.add(new Option(key.label, key.id));
            const region = RemoteFace.add(face, key, "key");
            region.onclick = () => selectButton(i, false);
            return region;
        });
        viewport.scrollTop = 0;
        selectButton(0, false);
    }

    function selectHandset() {
        const p = library.profiles[handset.value];
        // Keep an explicit None distinct from a device we have not visited yet.
        draft[role.value] = p ? { profile: p.id, revision: p.revision, mode: "ip_only" } : null;
    }

    function chooseRole() {
        const choice = draft[role.value];
        handset.replaceChildren(new Option("None", ""));
        library.profiles.forEach((p, i) => {
            if (p.device !== role.value) return;
            const match = p.id === choice?.profile && p.revision === choice.revision;
            handset.add(new Option(p.name + " (v" + p.revision + ")", String(i), false, match));
        });
        if (choice && !handset.value) {
            handset.add(new Option("Missing: " + choice.profile, "missing", false, true));
        } else if (choice === undefined && handset.options.length === 2) {
            // Only None and one matching handset.
            handset.selectedIndex = 1;
            selectHandset();
        }
        draw();
    }

    role.onchange = chooseRole;
    handset.onchange = () => {
        selectHandset();
        chooseRole();
    };
    button.onchange = () => selectButton(button.selectedIndex, true);
    binding.onchange = () => {
        const choice = draft[role.value];
        const overrides = (choice.overrides ??= {});
        if (!binding.value) delete overrides[button.value];
        else if (binding.value === "off") overrides[button.value] = { unavailable: "Disabled in this room." };
        else overrides[button.value] = { action: JSON.parse(binding.value) };
        if (!Object.keys(overrides).length) delete choice.overrides;
        // A changed IP intent must never inherit the preceding intent's backup.
        if (choice.ir) delete choice.ir.commands[button.value];
        selectButton(button.selectedIndex, false);
    };
    el("resetRemotes").onclick = () => {
        draft = structuredClone(library.defaults);
        chooseRole();
        report(
            "remoteResult",
            "Default handsets selected for all devices. Save to clear button overrides. Your layout files stay in place.",
        );
    };
    el("closeRemotes").onclick = () => dialog.close();
    function clear() {
        library = draft = regions = targets = null;
        destination.replaceChildren();
        manual.value = group.value = command.value = "";
        write("emitterHint", "");
        face.replaceChildren();
        for (const control of [handset, button, binding]) control.replaceChildren();
    }
    dialog.onclose = clear;
    function open(equipment) {
        withSetup(async () => {
            if (equipment) role.value = equipment;
            dialog.showModal();
            show("remoteForm", false);
            report("remoteResult", "Loading handsets...");
            try {
                const data = await api("remote-settings", {});
                if (!dialog.open) return;
                library = data;
                draft = structuredClone(data.selected);
                show("remoteForm", true);
                chooseRole();
                report("remoteResult", "");
            } catch (error) {
                report("remoteResult", error.message, true);
            }
        });
    }
    el("editRemotes").onclick = () => open();
    action("remoteForm", "remoteResult", "Saving layouts...", async () => {
        const selected = {};
        for (const [name, choice] of Object.entries(draft)) {
            if (choice === null) continue;
            if (choice.mode && choice.mode !== "ip_only" && (!choice.ir?.destination || !choice.ir?.device)) {
                role.value = name;
                chooseRole();
                throw Error("Select an IR destination and enter its learned device name.");
            }
            selected[name] = choice;
        }
        const data = await api("remote-settings", { previous: library.selected, selected });
        dialog.close();
        display(data);
        report("status", "Remote layouts saved.");
    });
    function showRemoteSetup(enabled, error) {
        if (!enabled && dialog.open) dialog.close();
        show("remoteWarning", Boolean(error));
        write("remoteWarning", error ?? "");
    }
    return { open, show: showRemoteSetup };
}
