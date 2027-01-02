/* global RejectedRequest, dialUpdates, withSetup, openDeviceForm, keyboardUsage, api, current, dialPreview, el, pollState, report, bindEditor, show, write */
/* exported showDial, sendInput, suspendDial */

"use strict";

let dial,
    syncEditor,
    showPlayerKeys,
    shieldText,
    receipt,
    sending = false,
    generation = 0,
    releaseGuide = false;

function localKeyHint(page) {
    if (page === "favorites") return "Use keyboard and press Esc to go back. Tab stops keyboard control.";
    if (page === "network") return "Use keyboard and press Esc for Settings. Tab stops keyboard control.";
    if (["shortcuts", "choices", "pairing", "scene-preview"].includes(page))
        return "Use keyboard for Up, Down, Enter and Esc. Tab stops keyboard control.";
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
    if (frame.shortcuts) hint += " Use keyboard for shortcuts.";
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
        button.textContent = enabled ? "Stop keyboard" : "Use keyboard";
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

// Bind edits to the field the browser showed. Keep the draft only in
// this input. The normal player shortcuts have their own focus target.
function bindShieldText() {
    const input = el("shieldDraft");
    const send = el("sendShieldText");
    const feedback = (message, error = false) => report("textFeedback", message, error);
    const uncertain = "Delivery unknown. Check the TV before sending again.";
    let target, pending;
    function validate() {
        const text = input.value;
        const invalid = /[\p{Cc}\u2028\u2029]/u.test(text) || new TextEncoder().encode(text).length > 96;
        send.disabled = !target || Boolean(pending) || !text.trim() || invalid;
        input.disabled = !target || Boolean(pending);
        return invalid;
    }
    input.oninput = () => {
        const invalid = validate();
        feedback(invalid ? "Use one line of up to 96 UTF-8 bytes." : "", invalid);
    };
    function finish(message, error = true) {
        clearTimeout(pending?.timer);
        pending = undefined;
        feedback(message, error);
        validate();
    }
    function check(receipt) {
        if (!pending?.id || receipt?.id !== pending.id || receipt.state === "pending") return;
        if (receipt.state === "submitted") finish("Sent to Shield. Check the TV for the result.", false);
        else if (receipt.state === "blocked") finish("Text withheld. Check the app and receiver input.");
        else finish(uncertain);
    }
    send.onclick = async () => {
        validate();
        if (send.disabled) return;
        const { version, revision } = target;
        const text = input.value;
        input.value = "";
        const job = {};
        pending = job;
        validate();
        feedback("Checking Shield...");
        try {
            const { textReceipt } = await api("shield-text", { version, revision, text });
            if (pending !== job) return;
            job.id = textReceipt.id;
            job.timer = setTimeout(() => finish(uncertain), 6000);
            check(textReceipt);
            check(current?.textReceipt);
        } catch (error) {
            if (pending !== job) return;
            finish(
                error instanceof RejectedRequest ? "Text refused. Check the Shield field again." : uncertain,
            );
        }
        void pollState();
    };
    return {
        display(data) {
            const next = data.textTarget;
            const active =
                next && data.watch?.active && next.version === data.dial?.version && !data.dial.screenDark;
            if (
                !active ||
                next.app !== target?.app ||
                next.version !== target?.version ||
                next.revision !== target?.revision
            ) {
                if (input.value) feedback("Draft cleared. The destination changed.");
                input.value = "";
            }
            target = active ? next : undefined;
            show("shieldKeyboard", Boolean(target));
            write("textDestination", target ? "Active app on Shield - " + target.app : "");
            check(data.textReceipt);
            validate();
        },
        clear() {
            if (pending) finish(uncertain);
            input.value = "";
            this.display({});
        },
    };
}

function suspendDial() {
    shieldText?.clear();
    ++generation;
    const unresolved = sending || (receipt && !receipt.finished);
    const out = receipt?.out ?? sending;
    clearReceipt();
    if (unresolved) report(out, "Reply interrupted. Check the device first.", true);
    sending = false;
    dial?.close();
    releaseGuide = false;
}
function playTime(seconds) {
    const two = (n) => String(n).padStart(2, "0");
    const minutes = Math.floor(seconds / 60);
    const head = minutes < 60 ? minutes : Math.floor(minutes / 60) + ":" + two(minutes % 60);
    return head + ":" + two(seconds % 60);
}

// The firmware joins the samples. Never merge a dashboard from an
// earlier app with a newer control frame, or advance a paused clock.
function showPlayback(playing) {
    show("nowPlaying", Boolean(playing));
    if (!playing) {
        el("playDetails").open = false;
        return;
    }
    write("playerName", playing.player);
    write(
        "playState",
        playing.state ? "Cast " + playing.state.toLowerCase() + (playing.live ? " | Live" : "") : "",
    );
    const timed = playing.duration > 0 && Number.isFinite(playing.elapsed);
    show("playTimeline", timed);
    if (timed) {
        el("playProgress").max = playing.duration;
        el("playProgress").value = playing.elapsed;
        write("playTime", playTime(playing.elapsed) + " / " + playTime(playing.duration));
    }
    for (const field of ["Input", "App", "Mode", "Audio", "Video", "Codecs"]) {
        const id = "play" + field;
        const value = playing[field.toLowerCase()];
        write(id, value || "");
        el(id).parentElement.hidden = !value;
    }
    const keys = playing.keys;
    show("transport", keys.length > 0);
    for (const button of el("transport").children) {
        const key = button.dataset.playback;
        button.hidden =
            !keys.includes(key) || (keys.includes("toggle") && (key === "play" || key === "pause"));
    }
}

// A button can stay mounted while the route changes under the finger.
// Bind its press to the displayed controls just like a dial gesture.
function bindControl(button, input) {
    let down;
    const begin = () => {
        down = current?.dial?.version;
    };
    button.onpointerdown = begin;
    button.onpointercancel = () => {
        down = undefined;
    };
    button.onkeydown = (event) => {
        if (event.key !== " " && event.key !== "Enter") return;
        if (event.repeat) event.preventDefault();
        else begin();
    };
    button.onclick = (event) => {
        const version = down ?? (event.detail === 0 ? current?.dial?.version : undefined);
        down = undefined;
        if (button.hidden || button.disabled) return;
        if (!version || version !== current?.dial?.version) {
            report(controlStatus(input), "Room changed. Tap again.", true);
            return;
        }
        sendInput({ ...input, version });
    };
}

function controlStatus(input) {
    if (input.playback) return "playFeedback";
    return input.remote ? input.remote + "Feedback" : "feedback";
}

function showCast(data) {
    const frame = data.dial;
    const active = frame?.casting;
    const ready = data.watch.active && data.connected.shield && frame?.castReady;
    const message = !active && data.cast.message;
    show("castPanel", ready || active || message);
    show("watchCast", ready || active);
    write("watchCast", active ? "Stop watching Cast" : "Watch Cast");
    const sample = data.readings.cast;
    let text = "";
    if (message) text = message;
    else if (!active) text = "Read progress from an existing Cast session on this Shield.";
    else if (!frame.nowPlaying?.state) {
        if (!sample) text = "Waiting for a fresh Cast reading.";
        else if (sample.active_input === false || sample.hdmi_standby) text = "Cast reports HDMI inactive.";
        else text = "No Cast playback reported. Native apps may not share progress.";
    }
    if (
        active &&
        ready &&
        frame.nowPlaying?.state &&
        sample?.playback?.state === frame.nowPlaying.state.toUpperCase() &&
        frame.nowPlaying.app === data.readings.shield?.app_id &&
        !sample?.stale &&
        !sample?.error &&
        sample?.active_input !== false &&
        !sample?.hdmi_standby
    ) {
        const tracks = sample?.playback?.captions;
        if (!tracks) text = "Cast subtitle tracks unknown.";
        else if (!tracks.listed) text = "Cast lists no subtitle tracks.";
        else {
            const selected = Number.isInteger(tracks.selected)
                ? tracks.selected + " selected."
                : "Selection unknown.";
            text = "Cast subtitles and captions. " + tracks.listed + " listed. " + selected;
        }
    }
    write("castState", text);
    show("castState", Boolean(text));
}

function showDial(data) {
    if (data.textTarget && !shieldText) shieldText = bindShieldText();
    shieldText?.display(data);
    const frame = data.dial;
    if (frame && !dial) syncEditor = bindEditor();
    syncEditor?.(data.pairing ? data.setupRevision : undefined);
    showPlayback(frame?.nowPlaying);
    showCast(data);
    show("editButtons", Boolean(frame));
    show("editShortcuts", Boolean(frame));
    if (!frame) {
        showPlayerKeys?.(false);
        show("dialPreview", false);
        report("feedback", data.dialError || "Reload settings to open the dial.", true);
        return undefined;
    }
    if (current?.dialError) report("feedback", "");
    if (!dial) {
        dial = dialPreview(el("dialPreview"), (version, gesture) => sendInput({ version, gesture }));
        const svg = el("dialPreview").querySelector("svg");
        svg.setAttribute("aria-label", "Live room controls");
        el("pages").onclick = (event) => {
            const page = event.target.dataset.page;
            if (page) sendInput({ page });
        };
        el("editShortcuts").onclick = () => sendInput({ page: "shortcuts" });
        showPlayerKeys = bindPlayerKeys();
        for (const button of el("transport").children)
            bindControl(button, { playback: button.dataset.playback });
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
    // A clock tick changes paint without canceling a held control.
    const changed = frame.version !== current?.dial?.version || el("dialPreview").hidden;
    if (changed || frame.paint !== current?.dial?.paint) {
        // A press can change the input version before its outcome arrives.
        // Keep its caption through those frames, but never across navigation.
        dial.live(frame.commands, frame.version, receipt?.caption && receipt.page === frame.page);
    }
    followReceipt(frame);
    const output = frame.output || [];
    show("equipmentHistory", output.length > 0 || frame.hasSceneHistory);
    show("sceneReport", frame.hasSceneHistory);
    write("equipmentLog", output.slice().reverse().join("\n"));
    for (const button of el("pages").children)
        button.setAttribute("aria-pressed", button.dataset.page === frame.page);
    write(
        "dialPage",
        frame.screenDark
            ? "Screen off"
            : frame.page === "scenes"
              ? "Scenes"
              : frame.page === "scene-preview"
                ? "Preview"
                : frame.page,
    );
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
            "Turn the dial or drag to scroll. Tap the zoom level to enlarge the keys. Close returns to the scene.",
        scenes: switching
            ? "Tap Cancel to stop the change or choose another scene."
            : "Tap Preview to check a scene. Tap a tile to change power, outlets, input and sound.",
        "scene-preview": "Preview only. Scroll to see the steps. Go back to Scenes to start.",
        keypad: switching
            ? "Tap Done to close the keypad. Open Scenes to cancel the change."
            : "Dimmed keys are unavailable. Back and Home control the player. Tap Done to close the keypad.",
        shortcuts:
            "Choose Listen, then Use keyboard, or choose the keys manually. Save updates pages/shortcuts.jsonc. Hold Ctrl on Home to see assignments.",
        choices: "Turn the dial or drag to scroll. Tap a value to apply it or Back to cancel.",
        network: "Use the Webmin address on the same Wi-Fi. Back returns to Settings.",
        settings: "Scroll to Pair equipment to connect devices. Display changes are saved to display.jsonc.",
        pairing:
            "Choose a device on the dial. For a Shield code, Home Assistant token or manual address, the device form opens on this page.",
    };
    let instructions = frame.screenDark
        ? "Tap the black dial once to wake it. The first tap sends no command."
        : help[frame.page];
    if (scene && (frame.page === "home" || frame.page === "scenes")) {
        const status = scene.hint || scene.reason || scene.step || "Confirmed";
        const blocked = scene.state === "blocked";
        const progress = switching ? "Checking " : blocked ? "Blocked. " : "";
        if (blocked && !frame.screenDark) {
            if (!data.watch.active && Object.values(data.connected).some(Boolean))
                instructions = "Choose Resume updates before trying again.";
            else if (frame.page === "home") instructions = "Open Scenes to retry.";
            else if (scene.slot === 0) instructions = "Tap Retry off to check the room again.";
            else instructions = "Choose the scene again to retry.";
        }
        instructions = scene.label + " | " + progress + status + ". " + instructions;
    }
    write("instructions", instructions);
    const shield = data.readings.shield;
    const shieldKeys = Boolean(data.watch.active && shield?.on && shield.buttons && !shield.stale);
    show("tvRemote", Boolean(data.watch.active && data.readings.tv?.on));
    show("shieldRemote", shieldKeys);
    el("shieldToggle").disabled = !shieldKeys || !shield.app_id;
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
        bindControl(button, { remote: device, key });
        group.append(button);
    }
}

// A POST admits input. Only the matching subsequent observation can
// report a result. A different tab may use the same login and picture.
function clearReceipt() {
    if (!receipt) return;
    clearTimeout(receipt.timer);
    report(receipt.out, "");
    receipt = undefined;
}

function commandMessage(feedback) {
    const { state, text } = feedback;
    if (state === "uncertain") return "Uncertain. " + text + ".";
    if (state === "blocked") {
        const tip = {
            "API unavailable": "Check the device connection.",
            "TV volume unavailable":
                "LG volume and mute are unavailable. For Denon audio, assign receiver controls in Remote layouts.",
            "Requires API": "Connect this device in Room tools.",
            "No IR command": "Check the infrared assignment.",
            "Disc keys need IR": "Choose an IR mode and assign a learned command in Remote layouts.",
            "Tray IR not assigned": "Open / Close needs an explicit Learned IR key assignment.",
            "No app reported": "Open the app on the player first.",
            "Set volume limit": "Set Volume limit under Denon receiver.",
            "Room busy": "Wait for the current action.",
        }[text];
        return "Blocked. " + (tip || text + ".");
    }
    if (state === "cancelled") return "Cancelled. Check the current state.";
    if (state === "sent") return text + ". Check the device.";
    if (state === "accepted") return text + ". State not verified.";
    return text;
}

// A check can outlast the browser's wait. Show a warning without
// discarding a later matching reading or sending the action again.
function displayReceipt(watch, message, error) {
    watch.message = message;
    if (watch.caption) {
        report(watch.out, "");
        dial.notice(message, error, watch.finished ? 2400 : 8000);
    } else report(watch.out, message, error);
    watch.notify?.(message, watch.finished);
}

function followReceipt(frame) {
    const watch = receipt;
    if (!watch || frame.serial < watch.serial || watch.finished) return undefined;
    watch.serial = frame.serial;
    if (watch.page !== frame.page) watch.caption = false;
    const result =
        frame.feedback?.id === watch.id
            ? frame.feedback
            : { state: "uncertain", text: "Check the device first" };
    if (watch.slow && result.state === "pending") return watch.message;
    const message = commandMessage(result);
    if (watch.message === message) return message;
    watch.finished = result.state !== "pending";
    displayReceipt(watch, message, ["blocked", "cancelled", "uncertain"].includes(result.state));
    clearTimeout(watch.timer);
    watch.timer = setTimeout(
        () => {
            if (receipt !== watch) return;
            if (watch.finished) {
                clearReceipt();
                return;
            }
            watch.slow = true;
            displayReceipt(watch, "Still waiting. Check the device first.", true);
        },
        watch.finished ? 4200 : 8000,
    );
    return message;
}

async function sendInput(input, notify) {
    if (el("interrupted").open) return "Waiting for a fresh reading.";
    if (!current?.dial || sending) {
        if (input.gesture) dial.inputResult(409);
        if (sending && input.guide === false) releaseGuide = true;
        const hint = "Wait for the puck. Nothing sent.";
        report(controlStatus(input), hint, true);
        return hint;
    }
    if (current.dial.page === "pairing" && !current.pairing && !input.page) {
        if (input.gesture) dial.inputResult(409);
        withSetup(() => el("dialPreview").scrollIntoView({ block: "center" }));
        return "Finish pairing";
    }
    const active = generation;
    let releaseAt;
    clearReceipt();
    const out = controlStatus(input);
    sending = out;
    report(out, "Sending to puck...");
    try {
        const data = await api("input", { version: current.dial.version, ...input });
        if (active !== generation) return "";
        if (current.dial.serial <= data.dial.serial) releaseAt = data.inputVersion;
        sending = false;
        dialUpdates.receipt(data.dial.serial);
        // Suppress the next queued turn after a timeout or remote takeover.
        if (input.gesture) dial.inputResult(204, data.inputVersion, data.receipt ? "" : data.message);
        let message = data.message;
        if (data.receipt) {
            receipt = {
                id: data.receipt,
                serial: data.dial.serial,
                page: data.dial.page,
                out,
                caption: Boolean(input.gesture),
                notify,
            };
            message = followReceipt(current.dial.serial > data.dial.serial ? current.dial : data.dial);
        } else report(out, message);
        if (data.setupDevice) openDeviceForm(data.setupDevice);
        if (data.dial?.page === "pairing" && !data.pairing)
            withSetup(() => el("dialPreview").scrollIntoView({ block: "center" }));
        return message;
    } catch (error) {
        if (active !== generation) return "";
        sending = false;
        releaseGuide = false;
        if (input.gesture) {
            dial.inputResult(409);
            dial.notice(error.message, true);
        }
        report(out, error.message, true);
        await pollState();
        return error.message;
    } finally {
        if (active === generation && releaseGuide && !sending) {
            releaseGuide = false;
            sendInput({ guide: false, version: releaseAt ?? current.dial.version });
        }
    }
}
