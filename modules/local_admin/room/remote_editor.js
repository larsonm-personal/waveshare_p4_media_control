/* global el, show, write, withSetup, action, api, display, report, RemoteFace, compressionChoices, setupIrEditor, setupRokuEditor, buttonEdits */
/* exported setupRemoteEditor */
"use strict";

function setupRemoteEditor() {
    const dialog = el("remoteDialog");
    const role = el("remoteRole");
    const handset = el("remoteProfile");
    const face = el("remoteFace");
    const restore = el("restoreHandset");
    const restoring = new Set();
    const button = el("remoteButton");
    const buttonSize = el("remoteButtonSize");
    const visibility = el("remoteVisibility");
    const binding = el("remoteBinding");
    const viewport = el("remoteScroll");
    const mode = el("remoteMode");
    const undo = el("undoRemoteButton");
    const infrared = setupIrEditor(irChanged, () => selectButton(button.selectedIndex, false));
    const roku = setupRokuEditor(infrared);
    let library, draft, regions, visible, receiver, edits;

    function irChanged() {
        if (role.value === "roku") roku.update();
        else showEdit();
    }

    function showRoute() {
        const choice = draft[role.value];
        if (mode.value === "ip_only") {
            infrared.edit(null);
        } else {
            choice.ir ??= { destination: "", device: role.value, commands: {} };
            infrared.edit(choice.ir, library.recorder, role.value);
        }
    }

    mode.onchange = () => {
        const choice = draft[role.value];
        choice.mode = mode.value;
        if (mode.value === "ip_only" && choice.ir && (!choice.ir.destination || !choice.ir.device))
            delete choice.ir;
        showRoute();
        selectButton(button.selectedIndex, false);
    };

    const volumeLabels = {
        volume_up: "Denon volume up",
        volume_down: "Denon volume down",
        mute: "Denon toggle mute",
    };

    // Assignments without a dedicated button on the stock handset.
    const extraKeys = {
        receiver: { setup_open: "Open Setup", setup_close: "Close Setup" },
        tv: {
            wheel_up: "TV wheel up",
            wheel_down: "TV wheel down",
            tv_cc: "TV CC button",
            home_hub: "TV Home Hub",
            info: "TV Info",
            exit: "TV Exit",
            play: "TV Play",
            pause: "TV Pause",
            stop: "TV Stop",
            rewind: "TV Rewind",
            forward: "TV Fast forward",
        },
        shield: {
            app_menu: "Android Menu",
            settings: "Android Settings",
            captions_toggle: "Toggle captions",
            play: "Play",
            pause: "Pause",
            previous: "Previous",
            next: "Next",
        },
    };
    const compressionLevels = { off: "Off", low: "Low", medium: "Medium", high: "High", auto: "Auto" };

    function compressionHint(value) {
        const limit = receiver?.compression_limit;
        let status = "Waiting for receiver audio.";
        if (limit === "No Auto" && value === "auto") status = "DTS does not offer Auto.";
        else if (limit && limit !== "No Auto") status = compressionChoices(limit) + ".";
        else if (receiver?.on && receiver.signal?.compression)
            status = "Current level is " + receiver.signal.compression + ".";
        return "Denon Dynamic Compression. " + status + " No IR backup.";
    }

    // The stock receiver handset lists the supported inputs even when it is
    // unselected. A remapped button's caption may name a different source.
    function receiverInputs(data) {
        const id = data.defaults.remotes.receiver?.profile;
        const stock = data.originals[id]?.profile ?? data.profiles.find((p) => p.id === id);
        const labels = new Map();
        for (const { action, label } of stock?.buttons ?? []) {
            if (action?.action === "receiver.input") labels.set(action.value, label);
        }
        return labels;
    }

    function inputLabel(id) {
        const name = Object.hasOwn(library.tv_inputs, id) && library.tv_inputs[id];
        return name && name !== id ? "LG " + id + " - " + name : "LG " + id;
    }

    function label(key) {
        if (key.action?.action === "tv.input") return inputLabel(key.action.value);
        if (key.action?.action === "receiver.input") {
            const code = key.action.value;
            const name = library.receiverInputs.get(code);
            return "Denon " + (name && name !== code ? name + " (" + code + ")" : code);
        }
        if (key.action?.action === "receiver.volume") return volumeLabels[key.action.key];
        if (key.action?.action === "receiver.compression")
            return "Denon DRC - " + compressionLevels[key.action.value];
        if (key.action?.action === "remote.ir") return "Learned IR key";
        const extra = extraKeys[role.value];
        if (extra && Object.hasOwn(extra, key.action?.key)) return extra[key.action.key];
        return key.action?.key?.replaceAll("_", " ") ?? key.action?.value ?? key.unavailable;
    }

    function describe(key, buttonInfo = key) {
        let reason = key?.unavailable;
        const action = key?.action;
        if (action?.action === "tv.input") {
            reason = Object.hasOwn(library.tv_inputs, action.value)
                ? "Selects this input on the LG TV. No IR backup."
                : "The TV is not reporting this input. The saved assignment is inactive.";
        } else if (action?.action === "receiver.input") {
            reason = "Selects the Denon main-zone input. The receiver must be on. No IR backup.";
        } else if (action?.action === "receiver.compression") {
            reason = compressionHint(action.value);
        } else if (action?.action === "receiver.volume") {
            reason = "Controls the Denon main zone. Set a room volume limit first. No IR backup.";
        }
        if (role.value === "tv" && action?.key === "input" && mode.value !== "ir_only")
            reason = "Original Input needs IR. For IP, choose TV Home Hub or a listed input.";
        if (role.value === "tv" && Object.hasOwn(extraKeys.tv, action?.key)) {
            if (action.key === "home_hub" && mode.value !== "ir_only")
                reason = "One tap requests Home Hub. To switch inputs, assign a listed TV input instead.";
            else if (action.key === "tv_cc")
                reason = "Sends CC once to the TV. It may open a menu or toggle captions. No IR backup.";
            else if (action.key === "wheel_up" || action.key === "wheel_down")
                reason =
                    "One TV wheel step per tap. Turning the puck still scrolls the remote. No IR backup.";
            else if (mode.value !== "ir_only") reason = "Sends a key to the LG TV. Support varies by app.";
        }
        if (role.value === "receiver" && action?.key === "setup" && mode.value !== "ir_only")
            reason = "The original Setup toggle needs IR. For IP, choose Open Setup or Close Setup.";
        if (role.value === "receiver" && Object.hasOwn(extraKeys.receiver, action?.key))
            reason =
                mode.value === "ip_only"
                    ? "Sends one request to the Denon. The puck cannot see the menu."
                    : "For IR, use a matching open or close command. A toggle can do the opposite.";
        if (role.value === "shield" && Object.hasOwn(extraKeys.shield, action?.key)) {
            if (action.key === "captions_toggle")
                reason =
                    "One toggle in the current app. The puck cannot see whether captions are on. No IR backup.";
            else if (action.key === "settings")
                reason = "Sends the Android Settings key. Your physical remote keeps its shortcut.";
            else if (action.key === "app_menu")
                reason = "Sends Menu to the current app. Your physical remote keeps its shortcut.";
            else reason = "Sends one media key to the current app. Support varies by app.";
        }
        if (mode.value === "ir_only" && requiresIp(action))
            reason = "This key needs IP. Choose IP only or IP first to use it.";
        if (role.value === "tv" && action?.action === "remote.key" && Object.hasOwn(volumeLabels, action.key))
            reason =
                "The puck cannot change LG volume or mute. For Denon audio, choose an IP mode and assign a Denon volume or mute key.";
        if (role.value === "disc" && action?.action === "remote.key") {
            reason =
                mode.value === "ip_only"
                    ? "The puck uses learned IR for Blu-ray keys. Choose an IR mode to use this key."
                    : "Assign a verified command for this player and its remote mode.";
            if (action.key === "cc") reason += " CC is for caption setup. Check disc subtitles separately.";
        }
        if (buttonInfo?.ir_explicit_only && action?.action === "remote.key")
            reason =
                "Open / Close has no automatic IR backup. For manual use, select an IR mode and choose Learned IR key.";
        if (buttonInfo?.ir_protected && action?.action === "remote.ir")
            reason = "IR is blocked on this button. Choose another assignment or restore the original.";
        show(
            "remoteInputHint",
            key &&
                (role.value === "tv" || key.id === "tv_input" || action?.action === "tv.input") &&
                !action?.action.startsWith("receiver.") &&
                mode.value !== "ir_only" &&
                !Object.keys(library.tv_inputs).length,
        );
        const sources = key && !infrared.recording() ? RemoteFace.sources(currentProfile(), key) : [];
        reason = [reason, ...sources].filter(Boolean).join(" ");
        show("remoteReason", Boolean(reason));
        write("remoteReason", reason ?? "");
    }

    function requiresIp(action) {
        return (
            ["tv.input", "receiver.input", "receiver.volume", "receiver.compression"].includes(
                action?.action,
            ) ||
            Object.hasOwn(volumeLabels, action?.key) ||
            ["captions_toggle", "tv_cc", "wheel_up", "wheel_down"].includes(action?.key)
        );
    }

    function currentProfile() {
        if (role.value === "roku") return null;
        const id = draft[role.value]?.profile;
        if (restoring.has(id)) return library.originals[id].profile;
        const profile = library.profiles[handset.value];
        return profile?.damaged ? null : profile;
    }

    function showAssignments(profile, key, selected, protectedKey) {
        binding.replaceChildren(
            new Option(key.action ? "Original - " + label(key) : "Original - unassigned", ""),
            new Option("Disable this key", "off"),
        );
        if (
            mode.value !== "ip_only" &&
            (key.unavailable || key.ir_explicit_only || infrared.recording()) &&
            !protectedKey
        )
            binding.add(new Option("Learned IR key", JSON.stringify({ action: "remote.ir" })));

        // Both LG layouts share a key vocabulary. Keep a key in the first group that offers it.
        const seen = new Set(Array.from(binding.options, (option) => option.value));
        function group(title, actions) {
            const row = document.createElement("optgroup");
            row.label = title;
            for (const action of actions) {
                const value = JSON.stringify(action);
                if (seen.has(value)) continue;
                seen.add(value);
                row.append(new Option(label({ action }), value));
            }
            if (row.childElementCount) binding.append(row);
        }

        const remoteKey = (key) => ({ action: "remote.key", key });
        group(
            "Handset keys",
            profile.buttons
                .map((item) => item.action)
                .filter((action) => action && !["receiver.input", "tv.input"].includes(action.action)),
        );
        if (mode.value !== "ir_only") {
            group("More keys", Object.keys(extraKeys[role.value] ?? {}).map(remoteKey));
            if (role.value === "tv") {
                const keys = ["red", "green", "yellow", "blue", ..."1234567890"];
                group("TV colors and numbers", keys.map(remoteKey));
            }
            group(
                "TV inputs",
                Object.keys(library.tv_inputs).map((value) => ({ action: "tv.input", value })),
            );
            group(
                "Receiver inputs",
                Array.from(library.receiverInputs.keys(), (value) => ({ action: "receiver.input", value })),
            );
            if (role.value !== "receiver")
                group(
                    "Receiver volume",
                    Object.keys(volumeLabels).map((key) => ({ action: "receiver.volume", key })),
                );
            group(
                "Receiver compression",
                Object.keys(compressionLevels).map((value) => ({ action: "receiver.compression", value })),
            );
        }
        // A missing input or a switch to IR only must not silently reset a saved choice.
        if (selected?.action) group("Saved assignment", [selected.action]);
        binding.value = selected?.action ? JSON.stringify(selected.action) : selected ? "off" : "";
    }

    function buttonLabel(key, previous) {
        return key.label + (previous ? " (edited)" : "");
    }

    function showEdit() {
        const key = visible.buttons[button.selectedIndex];
        const previous = edits.previous(key.id);
        button.options[button.selectedIndex].text = buttonLabel(key, previous);
        show("remoteEdit", previous);
        if (!previous) return;
        const { binding: before, command, requiredRoute } = previous;
        const action = before?.action
            ? label(before)
            : before
              ? "the disabled state"
              : "the original setting";
        const name = library.recorder?.buttons.find((b) => b.token === command)?.label ?? command;
        let text = "Undo restores " + action + (command ? ' and IR "' + name + '"' : "") + ".";
        if (requiredRoute) {
            const route = requiredRoute.device + " on " + requiredRoute.destination;
            text = "Choose " + route + " to restore this key.";
            if (mode.value === "ip_only") text = "Select an IR mode first. " + text;
        }
        write("previousBinding", text);
        undo.disabled = Boolean(requiredRoute);
    }

    undo.onclick = () => {
        edits.undo(button.value);
        selectButton(button.selectedIndex, false);
    };

    function selectButton(index, center) {
        const profile = currentProfile();
        const key = visible.buttons[index];
        button.selectedIndex = index;
        const selected = draft[role.value].overrides?.[key.id];
        const effective = selected ?? key;
        const protectedKey = key.ir_protected === true;
        describe(effective, key);
        infrared.select(
            key.id,
            Boolean(
                protectedKey ||
                (key.ir_explicit_only && effective.action?.action !== "remote.ir") ||
                effective.unavailable ||
                requiresIp(effective.action) ||
                (infrared.recording() &&
                    mode.value === "ip_first" &&
                    effective.action?.action !== "remote.ir" &&
                    effective.action?.key !== "info"),
            ),
        );
        showAssignments(profile, key, selected, protectedKey);
        showEdit();
        const region = regions[index];
        RemoteFace.select(face, region);
        if (center) {
            const target = region.getBoundingClientRect();
            const box = viewport.getBoundingClientRect();
            viewport.scrollTop += target.top - box.top + (target.height - box.height) / 2;
        }
    }

    function draw() {
        const id = draft[role.value]?.profile;
        show("restoreHandsetRow", Boolean(id && Object.hasOwn(library.originals, id)));
        restore.checked = restoring.has(id);
        const p = currentProfile();
        show("remoteMap", Boolean(p));
        show("remoteRouting", Boolean(p));
        if (!p) {
            show("remoteEdit", false);
            infrared.edit(null);
            describe(null);
            return;
        }
        mode.value = draft[role.value].mode ?? "ip_only";
        showRoute();
        const choice = draft[role.value];
        const tags = choice.hide_tags ?? ["app_shortcut"];
        RemoteFace.visibility(visibility, p, tags, (next) => {
            choice.hide_tags = next;
            drawButtons(next, true);
        });
        drawButtons(tags);
    }

    function drawButtons(tags, keepPosition = false) {
        const profile = currentProfile();
        edits = buttonEdits(draft[role.value], library.selected.remotes[role.value]);
        visible = RemoteFace.filtered(profile, tags);
        // A replacement layout may tag every key. Keep it editable until the filter is corrected.
        if (!visible.buttons.length) visible = profile;
        const top = keepPosition ? viewport.scrollTop : 0;
        const id = keepPosition ? button.value : "";
        RemoteFace.draw(face, visible, true);
        button.replaceChildren();
        regions = visible.buttons.map((key, i) => {
            button.add(new Option(buttonLabel(key, edits.previous(key.id)), key.id));
            const region = RemoteFace.add(face, key, "key");
            region.onclick = () => selectButton(i, false);
            return region;
        });
        viewport.scrollTop = top;
        const index = visible.buttons.findIndex((key) => key.id === id);
        selectButton(Math.max(0, index), false);
    }

    restore.onchange = () => {
        const id = draft[role.value].profile;
        if (restore.checked) restoring.add(id);
        else restoring.delete(id);
        chooseRole();
    };

    function selectHandset() {
        restoring.delete(draft[role.value]?.profile);
        const p = library.profiles[handset.value];
        // Keep an explicit None distinct from a device we have not visited yet.
        draft[role.value] = p ? { profile: p.id, revision: p.revision, mode: "ip_only" } : null;
    }

    function chooseRole() {
        const keypad = role.value === "roku";
        el("remoteForm").classList.toggle("keypadMode", keypad);
        if (keypad) {
            roku.open();
            return;
        }
        const choice = draft[role.value];
        handset.replaceChildren(new Option("None", ""));
        library.profiles.forEach((p, i) => {
            if (p.device !== role.value) return;
            const preview = restoring.has(p.id);
            const match =
                p.id === choice?.profile && (preview || p.damaged || p.revision === choice.revision);
            let text = p.name + " (v" + p.revision + ")";
            if (preview) text = "Factory - " + library.originals[p.id].profile.name;
            else if (p.damaged) text = "Needs repair - " + p.name;
            handset.add(new Option(text, String(i), false, match));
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
        let next;
        if (binding.value === "off") next = { unavailable: "Disabled in this room." };
        else if (binding.value) next = { action: JSON.parse(binding.value) };
        edits.assign(button.value, next);
        selectButton(button.selectedIndex, false);
        const reason = el("remoteReason");
        if (!reason.hidden) reason.scrollIntoView({ block: "nearest" });
    };
    function loadSelection(selection) {
        restoring.clear();
        draft = structuredClone(selection.remotes);
        roku.load(selection.roku_ir);
        buttonSize.value = selection.remote_min_button_px;
        chooseRole();
    }
    el("resetRemotes").onclick = () => {
        loadSelection(library.defaults);
        report(
            "remoteResult",
            "Save to restore default handsets and button size, clear overrides and turn off Roku keys. Layout files stay in place.",
        );
    };
    el("closeRemotes").onclick = () => dialog.close();
    function clear() {
        library = draft = regions = visible = edits = null;
        infrared.clear();
        roku.load(null);
        write("previousBinding", "");
        visibility.replaceChildren();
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
                // A broken stock pair is absent from the validated list. Keep
                // it selectable for repair without showing it as a working key map.
                for (const { profile } of Object.values(data.originals)) {
                    if (!data.profiles.some((p) => p.id === profile.id))
                        data.profiles.push({ ...profile, damaged: true });
                }
                data.receiverInputs = receiverInputs(data);
                library = data;
                show("remoteForm", true);
                loadSelection(data.selected);
                report("remoteResult", "");
            } catch (error) {
                report("remoteResult", error.message, true);
            }
        });
    }
    el("editRemotes").onclick = () => open();
    action("remoteForm", "remoteResult", "Saving layouts...", async () => {
        const remotes = {};
        const replacements = {};
        for (const [name, choice] of Object.entries(draft)) {
            if (choice === null) continue;
            if (choice.mode && choice.mode !== "ip_only" && (!choice.ir?.destination || !choice.ir?.device)) {
                role.value = name;
                chooseRole();
                throw Error("Select an IR destination and enter its learned device name.");
            }
            remotes[name] = choice;
            if (restoring.has(choice.profile)) {
                const original = library.originals[choice.profile];
                replacements[choice.profile] = original.version;
                remotes[name] = { ...choice, revision: original.profile.revision };
            }
        }
        const route = roku.selection();
        if (route && (!route.destination || !route.device)) {
            if (role.value !== "roku") {
                role.value = "roku";
                chooseRole();
            }
            throw Error("Select the Roku IR puck and enter its learned device name, or choose Off.");
        }
        if (restoring.size) {
            const names = [...restoring].map((id) => library.originals[id].profile.name);
            if (
                !confirm(
                    "Replace the edited drawing and button map with factory files for " +
                        names.join(", ") +
                        "?",
                )
            ) {
                report("remoteResult", "No changes saved.");
                return;
            }
        }
        const selected = {
            remotes,
            remote_min_button_px: buttonSize.valueAsNumber,
            roku_ir: route,
        };
        const data = await api("remote-settings", {
            previous: library.selected,
            selected,
            restore: replacements,
        });
        dialog.close();
        display(data);
        report("status", "Remote layouts saved.");
    });
    function showRemoteSetup(enabled, error, denon) {
        receiver = denon;
        if (!enabled && dialog.open) dialog.close();
        if (dialog.open && draft && currentProfile()) {
            const key = visible.buttons[button.selectedIndex];
            const selected = draft[role.value].overrides?.[key.id] ?? key;
            if (selected.action?.action === "receiver.compression") describe(selected);
        }
        show("remoteWarning", Boolean(error));
        write("remoteWarning", error ?? "");
    }
    return { open, show: showRemoteSetup };
}
