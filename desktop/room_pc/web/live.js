/* global withSetup, openDeviceForm, keyboardUsage, api, current, dialPreview, display, el, local, paintPanel, pollState, report, settingsEditor, show, write */
/* exported showDial, sendInput */

"use strict";

// Local input drives the emulated touch controller and GPIO pins. Display the
// actual MIPI pixels above the common gesture surface. Webmin uses the P4's SVG.
let panel, panelVersion;
function attachPanel(svg) {
    const wrap = document.createElement("div");
    wrap.className = "panelWrap";
    svg.replaceWith(wrap);
    panel = document.createElement("canvas");
    panel.id = "panelSurface";
    panel.width = panel.height = 466;
    panel.hidden = true;
    wrap.append(svg, panel);
}

async function refreshPanel(version) {
    panelVersion = version;
    panel.hidden = true;
    try {
        const response = await fetch("/api/panel", { headers: { "X-Puck": "1" } });
        if (!response.ok) return;
        const bytes = new Uint8Array(await response.arrayBuffer());
        if (panelVersion !== version || bytes.length !== 466 * 466 * 2) return;
        const context = panel.getContext("2d", { alpha: false });
        paintPanel(context, context.createImageData(466, 466), bytes);
        panel.hidden = false;
    } catch {
        /* Keep the firmware's vector view until the next frame. */
    }
}

let dial,
    showPlayerKeys,
    sending = false,
    releaseGuide = false;

function localKeyHint(page) {
    if (page === "network") return "Use PC keys and press Esc for Settings. Tab stops keyboard control.";
    if (["shortcuts", "choices", "pairing"].includes(page))
        return "Use PC keys for Up, Down, Enter and Esc. Tab stops keyboard control.";
    return "";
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
        return;
    }
    if (current?.dialError) report("feedback", "");
    if (!dial) {
        dial = dialPreview(el("dialPreview"), (version, gesture) => sendInput({ version, gesture }));
        const svg = el("dialPreview").querySelector("svg");
        svg.setAttribute("aria-label", "Live room controls");
        if (local && frame.board) attachPanel(svg);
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
    if (frame.version !== current?.dial?.version || el("dialPreview").hidden) {
        dial.live(frame.commands, frame.version);
        if (panel) refreshPanel(frame.version);
    }
    const output = frame.output || [];
    show("equipmentHistory", output.length > 0);
    write("equipmentLog", output.slice().reverse().join("\n"));
    show("boardInfo", Boolean(frame.board));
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
    const onPlayer = frame.page === "home" || frame.page === "keypad";
    write(
        "keyDestination",
        localKeyHint(frame.page) ||
            (!frame.follow
                ? "Keyboard navigation is off."
                : onPlayer
                  ? frame.navigation + ". Arrows move, Enter selects, Esc goes back."
                  : "Local menu. Esc returns to the dial.") +
                (frame.shortcuts
                    ? " Use PC keys for shortcuts. Tab stops keyboard control."
                    : frame.follow
                      ? " Tab stops keyboard control."
                      : ""),
    );
    const help = {
        home: "Turn the dial to adjust Denon volume. Use Scenes to control the room. Dimmed compression buttons show why the setting is unavailable. LM means Loudness Management.",
        scenes: "Scenes can change power, outlets, input and sound. Tap Cancel in the center to stop a running scene.",
        keypad: "Back and Home control the selected player. Tap Done to close the keypad.",
        shortcuts:
            "Choose Listen, then Use PC keys, or choose the keys manually. Save updates pages/shortcuts.jsonc. Hold Ctrl on Home to see assignments.",
        choices: "Turn the dial or drag to scroll. Tap a value to apply it or Back to cancel.",
        network: "Use the Webmin address on the same Wi-Fi. Back returns to Settings.",
        settings: "Scroll to Pair equipment to connect devices. Display changes are saved to display.jsonc.",
        pairing:
            "Choose a device on the dial. For a Shield code, Home Assistant token or manual address, the device form opens on this page.",
    };
    const scene = frame.scene;
    let instructions = help[frame.page];
    if (scene && (frame.page === "home" || frame.page === "scenes")) {
        const status = scene.hint || scene.reason || scene.step || "Confirmed";
        const progress =
            scene.state === "pending" ? "Checking " : scene.state === "blocked" ? "Blocked by " : "";
        instructions = scene.label + " | " + progress + status + ". " + instructions;
    }
    write("instructions", instructions);
    for (const device of ["tv", "shield"])
        show(device + "Remote", Boolean(data.watch.active) && Boolean(data.readings[device]?.on));
    el("shieldToggle").disabled = !data.readings.shield?.app_id;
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
        if (input.gesture) dial.inputResult(204, data.inputVersion);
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
