/* global withSetup, openDeviceForm, keyboardUsage, api, current, dialPreview, display, el, local, paintPanel, pollState, report, settingsEditor, show, write */
/* exported showDial, sendInput */

"use strict";

// The interactive dial always uses firmware drawing commands. The emulated
// display is a separate read-only view, available on the local host only.
function bindPanelMonitor() {
    const info = el("boardInfo");
    const canvas = el("panelSurface");
    const status = el("panelStatus");
    const visible = () => info.open && !info.hidden;
    // Reserve the full square as soon as the monitor opens.
    canvas.hidden = false;
    status.hidden = false;
    let reading = false,
        pending = false;

    // The UART also carries input. Collapse updates during a read into one
    // request for the latest display and never wait for it to operate the dial.
    async function refresh() {
        pending = visible();
        if (!pending || reading) return;
        reading = true;
        while (pending) {
            pending = false;
            try {
                const response = await fetch("/api/panel", { headers: { "X-Puck": "1" } });
                if (!response.ok) throw Error("Panel unavailable");
                const bytes = new Uint8Array(await response.arrayBuffer());
                if (!visible()) break;
                const { width, height } = canvas;
                if (bytes.length !== width * height * 2) throw Error("Incomplete panel");
                const context = canvas.getContext("2d", { alpha: false });
                paintPanel(context, context.createImageData(width, height), bytes);
                status.textContent = "Emulated display (read-only)";
                canvas.style.visibility = "visible";
            } catch {
                canvas.style.visibility = "hidden";
                status.textContent = "Emulated display unavailable";
            }
        }
        reading = false;
    }

    info.ontoggle = () => {
        canvas.style.visibility = "hidden";
        status.textContent = "Reading emulated display...";
        return refresh();
    };
    return refresh;
}

let dial,
    refreshPanel,
    showPlayerKeys,
    sending = false,
    releaseGuide = false;

function localKeyHint(page) {
    if (page === "favorites") return "Use PC keys and press Esc to go back. Tab stops keyboard control.";
    if (page === "network") return "Use PC keys and press Esc for Settings. Tab stops keyboard control.";
    if (["shortcuts", "choices", "pairing"].includes(page))
        return "Use PC keys for Up, Down, Enter and Esc. Tab stops keyboard control.";
    return "";
}

function keyboardHint(frame) {
    const localHint = localKeyHint(frame.page);
    if (localHint) return localHint;
    let hint;
    if (!frame.follow) hint = "Keyboard navigation is off.";
    else if (frame.page !== "home" && frame.page !== "keypad") hint = "Local menu. Esc returns to the dial.";
    else if (frame.scene?.state === "pending") hint = "Player keys are paused during the scene change.";
    else if (frame.navigation === "No player") hint = "No player available for navigation.";
    else if (frame.navigationKeys.length) {
        const keys = frame.navigationKeys.map((key) => {
            if (key === "select") return "Enter (OK)";
            if (key === "back") return "Esc (Back)";
            return key[0].toUpperCase() + key.slice(1);
        });
        const list = new Intl.ListFormat("en", { type: "disjunction" });
        hint = frame.navigation + ". Use " + list.format(keys) + ".";
    } else hint = frame.navigation + ". Arrows move, Enter selects, Esc goes back.";
    if (frame.shortcuts) hint += " Use PC keys for shortcuts.";
    if (frame.follow || frame.shortcuts) hint += " Tab stops keyboard control.";
    return hint;
}

// A browser acts as a momentary keyboard only while this button has focus.
// Keep normal browser shortcuts and typing out of the room controls.
function bindPlayerKeys() {
    const navigation = new Set([
        "ArrowUp",
        "ArrowDown",
        "ArrowLeft",
        "ArrowRight",
        "Enter",
        "NumpadEnter",
        "Escape",
        "Home",
    ]);
    let shortcuts = false,
        localList = false,
        hold,
        guide = false;
    const button = el("playerKeys");
    const mode = el("navigationMode");
    const active = () => button.getAttribute("aria-pressed") === "true";
    const listen = (enabled) => {
        button.setAttribute("aria-pressed", String(enabled));
        button.textContent = enabled ? "Stop PC keys" : "Use PC keys";
    };
    function release() {
        clearTimeout(hold);
        if (guide) {
            guide = false;
            sendInput({ guide: false });
        }
    }
    const stop = () => {
        release();
        listen(false);
    };
    button.onkeyup = (event) => {
        if (!event.ctrlKey) release();
    };
    button.onclick = () => {
        button.focus();
        listen(!active());
    };
    button.onblur = stop;
    window.addEventListener("blur", stop);
    button.onkeydown = (event) => {
        if (!active() || event.metaKey || event.isComposing) return;
        if (event.repeat) return;
        clearTimeout(hold);
        if (event.key === "Control" && !event.altKey && !event.shiftKey && !localList) {
            // Keep quick chords on the immediate path. The P4 decides whether to show the guide.
            hold = setTimeout(() => {
                guide = true;
                sendInput({ guide: true });
            }, 400);
            return;
        }
        const usage = keyboardUsage(event.code);
        if (!usage) return;
        const modified = event.ctrlKey || event.altKey;
        if (modified) {
            if (!shortcuts || event.ctrlKey === event.altKey || event.getModifierState("AltGraph")) return;
        } else if (event.shiftKey || (!localList && mode.value !== "follow") || !navigation.has(event.code))
            return;
        event.preventDefault();
        event.stopPropagation();
        if (modified && !sending) guide = false;
        sendInput(
            modified ? { usage, modifier: event.ctrlKey ? "ctrl" : "alt", shift: event.shiftKey } : { usage },
        );
    };
    mode.onchange = () => sendInput({ follow: mode.value === "follow" });
    return (follow, hasShortcuts = false, page) => {
        localList = Boolean(localKeyHint(page));
        shortcuts = hasShortcuts || page === "shortcuts";
        button.disabled = !follow && !shortcuts && !localList;
        if (button.disabled) stop();
        mode.value = follow ? "follow" : "off";
    };
}

// A modal keeps live taps and keyboard shortcuts out of the draft. The second
// preview has no input callback and cannot issue a gesture to the room.
function bindEditor() {
    const dialog = el("buttonDialog"),
        root = el("settingsEditor");
    const preview = dialPreview(el("draftPreview"));
    let revision;
    const editor = settingsEditor(root, submit, () => dialog.close(), preview, true);
    dialog.oncancel = (event) => {
        if (root.inert) event.preventDefault();
    };
    dialog.onclose = () => {
        preview.close();
        editor.close();
    };
    el("editButtons").onclick = async () => {
        const button = el("editButtons");
        button.disabled = true;
        try {
            const data = await api("buttons");
            revision = data.revision;
            editor.open("pages", data);
            dialog.showModal();
            dialog.scrollTop = 0;
        } catch (error) {
            report("feedback", error.message, true);
        } finally {
            button.disabled = false;
        }
    };
    async function submit(_section, bytes, render) {
        try {
            const result = await api("buttons", {
                revision,
                action: render ? "preview" : "apply",
                draft: new TextDecoder().decode(bytes),
            });
            if (render) {
                editor.showDraft(result);
                el("draftPreview").scrollIntoView({ block: "nearest" });
                return;
            }
            await pollState();
            dialog.close();
            report("feedback", "Updated files in the pages folder.");
        } catch (error) {
            editor.result(0, error.message);
        }
    }
}

function showDial(data) {
    const frame = data.dial;
    show("editButtons", Boolean(frame));
    show("editShortcuts", Boolean(frame));
    if (!frame) {
        showPlayerKeys?.(false);
        show("dialPreview", false);
        show("boardInfo", false);
        report("feedback", data.dialError || "Reload settings to open the dial.", true);
        return undefined;
    }
    if (current?.dialError) report("feedback", "");
    if (!dial) {
        dial = dialPreview(el("dialPreview"), (version, gesture) => sendInput({ version, gesture }));
        const svg = el("dialPreview").querySelector("svg");
        svg.setAttribute("aria-label", "Live room controls");
        if (local) refreshPanel = bindPanelMonitor();
        el("pages").onclick = (event) => {
            const page = event.target.dataset.page;
            if (page) sendInput({ page });
        };
        el("editShortcuts").onclick = () => sendInput({ page: "shortcuts" });
        showPlayerKeys = bindPlayerKeys();
        bindEditor();
        remote("tv");
        remote("shield");
    }
    for (const [name, color] of Object.entries({
        fg: frame.colors.text,
        dim: frame.colors.secondary,
        accent: frame.colors.accent,
    })) {
        if (color) document.documentElement.style.setProperty("--" + name, color);
    }
    show("boardInfo", Boolean(frame.board));
    // Only compare clock frames when the input version alone cannot tell us to repaint.
    const changed = frame.version !== current?.dial?.version || el("dialPreview").hidden;
    const clock = data.readings.cast || current?.readings.cast;
    if (changed || (clock && JSON.stringify(frame.commands) !== JSON.stringify(current?.dial?.commands))) {
        dial.live(frame.commands, frame.version);
        refreshPanel?.();
    }
    const output = frame.output || [];
    show("equipmentHistory", output.length > 0 || frame.hasSceneHistory);
    show("sceneReport", frame.hasSceneHistory);
    write("equipmentLog", output.slice().reverse().join("\n"));
    if (frame.board) {
        const { frames, touches, pulses } = frame.board;
        write(
            "boardStats",
            "466 x 466 display | " +
                frames +
                " frames | " +
                touches +
                " touch reports | " +
                pulses +
                " knob pulses",
        );
    }
    for (const button of el("pages").children)
        button.setAttribute("aria-pressed", button.dataset.page === frame.page);
    write("dialPage", frame.page === "scenes" ? "Scenes" : frame.page);
    showPlayerKeys(frame.follow, frame.shortcuts, frame.page);
    write("keyDestination", keyboardHint(frame));
    const scene = frame.scene;
    const switching = scene?.state === "pending";
    const help = {
        home: switching
            ? "Open Scenes to cancel the change or pick another scene."
            : "Turn the dial to adjust Denon volume. Use Scenes to control the room. Dimmed compression buttons show why the setting is unavailable. LM means Loudness Management.",
        favorites: "Tap a wedge to use its action. Tap the center or press Esc to go back.",
        handsets: "Choose a remote. Tap Back in the center to return to the scene.",
        handset:
            "Turn the dial or drag to scroll. Tap the zoom level to enlarge the keys. Back returns to the scene.",
        scenes: switching
            ? "Tap Cancel to stop the change or choose another scene."
            : "Scenes can change power, outlets, input and sound.",
        keypad: switching
            ? "Tap Done to close the keypad. Open Scenes to cancel the change."
            : "Dimmed keys are unavailable. Back and Home control the player. Tap Done to close the keypad.",
        shortcuts:
            "Choose Listen, then Use PC keys, or choose the keys manually. Save updates pages/shortcuts.jsonc. Hold Ctrl on Home to see assignments.",
        choices: "Turn the dial or drag to scroll. Tap a value to apply it or Back to cancel.",
        network: "Use the Webmin address on the same Wi-Fi. Back returns to Settings.",
        settings: "Scroll to Pair equipment to connect devices. Display changes are saved to display.jsonc.",
        pairing:
            "Choose a device on the dial. For a Shield code, Home Assistant token or manual address, the device form opens on this page.",
    };
    let instructions = help[frame.page];
    if (scene && (frame.page === "home" || frame.page === "scenes")) {
        const status = scene.hint || scene.reason || scene.step || "Confirmed";
        const blocked = scene.state === "blocked";
        const progress = switching ? "Checking " : blocked ? "Blocked. " : "";
        if (blocked) {
            if (data.local && !data.watch.active && Object.values(data.connected).some(Boolean))
                instructions = "Choose Resume updates before trying again.";
            else if (frame.page === "home") instructions = "Open Scenes to retry.";
            else if (scene.slot === 0) instructions = "Tap Retry off to check the room again.";
            else instructions = "Choose the scene again to retry.";
        }
        instructions = scene.label + " | " + progress + status + ". " + instructions;
    }
    write("instructions", instructions);
    for (const device of ["tv", "shield"])
        show(device + "Remote", Boolean(data.watch.active) && Boolean(data.readings[device]?.on));
    el("shieldToggle").disabled = !data.readings.shield?.app_id;
    return dial.handset;
}

function remote(device) {
    const labels = {
        home: "Home",
        back: "Back",
        up: "Up",
        left: "Left",
        select: "OK",
        right: "Right",
        down: "Down",
    };
    if (device === "shield") labels.toggle = "Play / pause";
    const group = el(device + "Remote");
    for (const [key, label] of Object.entries(labels)) {
        const button = document.createElement("button");
        button.textContent = label;
        button.title = key;
        if (key === "toggle") button.id = "shieldToggle";
        button.setAttribute("aria-label", key === "toggle" ? label : key);
        button.onclick = () => sendInput({ remote: device, key });
        group.append(button);
    }
}

async function sendInput(input) {
    if (!current?.dial || sending) {
        if (input.gesture) dial.inputResult(409);
        if (sending && input.guide === false) releaseGuide = true;
        return "Room busy";
    }
    if (current.dial.page === "pairing" && !local && !current.pairing && !input.page) {
        if (input.gesture) dial.inputResult(409);
        withSetup(() => el("dialPreview").scrollIntoView({ block: "center" }));
        return "Finish pairing";
    }
    sending = true;
    const out = input.remote ? input.remote + "Feedback" : "feedback";
    report(out, "Sending...");
    try {
        const data = await api("input", { version: current.dial.version, ...input });
        sending = false;
        display(data);
        // Suppress the next queued turn after a timeout or remote takeover.
        if (input.gesture) dial.inputResult(204, data.inputVersion, data.message);
        report(out, data.message);
        if (data.setupDevice) openDeviceForm(data.setupDevice);
        if (data.dial?.page === "pairing" && !local && !data.pairing)
            withSetup(() => el("dialPreview").scrollIntoView({ block: "center" }));
        return data.message;
    } catch (error) {
        sending = false;
        if (input.gesture) dial.inputResult(409);
        report(out, error.message, true);
        await pollState();
        return error.message;
    } finally {
        if (releaseGuide && !sending) {
            releaseGuide = false;
            sendInput({ guide: false });
        }
    }
}
