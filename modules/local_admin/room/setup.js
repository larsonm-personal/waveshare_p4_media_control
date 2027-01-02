/* global action, api, bindHomeAssistant, devicePicker, current, display, el, report, show, value, withSetup, write */
/* exported denonDisplayLevel, denonLevel, pairingPending, chooseServer, clearPairing, openDeviceForm, saveConnection, forgetConnection, setupEnrollment, showSetup */

"use strict";

let discovery,
    chooseServer,
    canSetup = false;
const pending = new Map();
function pairingPending(device) {
    return pending.has(device);
}
function clearPairing(device) {
    if (!device) {
        for (const name of pending.keys()) clearPairing(name);
        return;
    }
    const prompt = pending.get(device);
    if (!prompt) return;
    pending.delete(device);
    clearInterval(prompt.timer);
    prompt.controller.abort();
    show(prompt.id + "Wait", false);
    report(prompt.id + "Result", "");
    if (device === "shield") {
        el("shieldCode").value = "";
        show("shieldFinish", false);
    }
    if (device === "home_assistant") {
        show("assign", false);
        el("switches").replaceChildren();
    }
}

async function cancelPrompt(device, { edited = false } = {}) {
    const prompt = pending.get(device);
    if (!prompt) return;
    const output = prompt.id + "Result";
    // An edit invalidates the old target immediately. Its reply can beat
    // the cancellation request, or the cancellation may never arrive.
    if (edited) clearPairing(device);
    try {
        await api("cancel-pairing", { device, attempt: prompt.attempt });
        if (pending.get(device) !== prompt) return;
        clearPairing(device);
        report(output, "Pairing cancelled.");
    } catch (error) {
        if (pending.get(device) === prompt) report(output, error.message, true);
    }
}

function countdown(device, prompt) {
    const end = Date.now() + current.pairingSeconds[device] * 1000;
    function tick() {
        const seconds = Math.ceil((end - Date.now()) / 1000);
        if (seconds <= 0) {
            clearPairing(device);
            report(prompt.id + "Result", "Pairing timed out. Start again.", true);
            return;
        }
        write(
            prompt.id + "Remaining",
            Math.floor(seconds / 60) + ":" + String(seconds % 60).padStart(2, "0") + " left",
        );
    }
    prompt.timer = setInterval(tick, 1000);
    tick();
    show(prompt.id + "Wait", true);
}

// Review the same address pair for a discovery result and a typed address.
// The server rechecks the saved address before contact and again before saving.
async function reviewConnection(device, form) {
    if (!current.connected[device]) return true;
    const saved = current.savedAddresses?.[device];
    if (!saved) throw Error("The saved address changed. Check the connection and try again.");
    const proposed = form.origin?.replace(/\/$/, "") || form.host;
    if (proposed === saved) return true;

    const [title, hint, accept] = {
        denon: [
            "Denon receiver",
            "Check the address on the receiver. The puck will verify the model (" +
                form.model +
                ") before saving. A new receiver needs its own volume limit.",
            "Verify and replace",
        ],
        tv: [
            "LG TV",
            "Approve the request on the intended TV. The saved connection stays active until approval.",
            "Pair new address",
        ],
        shield: [
            "Shield",
            "Check which screen shows the new code. The saved connection stays active until the code is accepted.",
            "Request new code",
        ],
        home_assistant: [
            "Home Assistant",
            "Check this server before sending a new token. Review the device assignments before saving.",
            "Use new token",
        ],
    }[device];
    const dialog = el("replaceDialog");
    write("replaceTitle", "Replace the " + title + " connection?");
    write("savedAddress", saved);
    write("proposedAddress", proposed);
    write("replaceHint", hint);
    write("replaceAccept", accept);
    dialog.returnValue = "";
    dialog.showModal();
    await new Promise((resolve) => {
        dialog.addEventListener("close", resolve, { once: true });
    });
    write("savedAddress", "");
    write("proposedAddress", "");
    if (dialog.returnValue !== "replace" || !canSetup) return false;
    form.replace = saved;
    return true;
}

async function pairingRequest(device, route, form) {
    const finish = route === "shield" || route === "assign";
    const preview = route === "check-links";
    if (!finish && !preview) {
        const id = device === "home_assistant" ? "ha" : device;
        if (!(await reviewConnection(device, form))) {
            report(id + "Result", "Saved connection kept.");
            return undefined;
        }
        clearPairing(device);
        pending.set(device, {
            id,
            attempt: crypto.randomUUID(),
            replace: form.replace,
            controller: new AbortController(),
        });
    }
    const prompt = pending.get(device);
    if (!prompt) throw Error("Start pairing again.");
    if (device === "tv") countdown(device, prompt);
    try {
        const data = await api(
            route,
            { ...form, attempt: prompt.attempt, replace: prompt.replace },
            prompt.controller.signal,
        );
        if (pending.get(device) !== prompt) return undefined;
        if (preview) return data;
        if (finish || device === "tv") {
            clearPairing(device);
            connectionSaved(data, form, device);
        } else countdown(device, prompt);
        return data;
    } catch (error) {
        if (pending.get(device) !== prompt) return undefined;
        if (!preview && route !== "assign") clearPairing(device);
        throw error;
    }
}

async function forgetConnection(device) {
    const revision = current.guide?.revision;
    if (!revision) throw Error("Unlock setup and check the saved connection again.");
    const address = current.savedAddresses?.[device];
    const names = {
        denon: "Denon receiver",
        tv: "LG TV",
        shield: "Shield",
        home_assistant: "Home Assistant",
    };
    const target = names[device] + (address ? " at " + address : "");
    if (!confirm("Forget the " + target + " connection on this puck?")) return false;
    return saveConnection("forget", { device, revision }, device);
}

async function saveConnection(actionName, form, kind = actionName) {
    if (actionName === "denon" && !(await reviewConnection(kind, form))) return false;
    connectionSaved(await api(actionName, form), form, kind);
    return true;
}

function connectionSaved(data, form, kind) {
    display(data);
    discovery.saved(kind, form.origin?.replace(/\/$/, "") || form.host);
}

let savedLimit;

function denonDisplayLevel(db) {
    return Number.isFinite(db) ? db + 80 : undefined;
}

function denonLevel(db) {
    return db + " dB (" + denonDisplayLevel(db) + " on the 0-98 scale)";
}

function showLimitHelp() {
    const input = el("limitDb");
    const help = "-79.5 to 0 dB in steps of 0.5";
    write("limitHelp", input.validity.valid ? help + ". " + denonLevel(input.valueAsNumber) : help);
}

function showVolumeLimit(data) {
    const limit = data.volumeLimit;
    show("volumeSetup", Boolean(data.connected.denon && data.dial));
    show("unlockLimit", !data.pairing);
    show("limitForm", Boolean(limit));
    if (JSON.stringify(savedLimit) === JSON.stringify(limit)) return;
    savedLimit = limit;
    report("limitResult", "");
    write(
        "limitSummary",
        limit ? "Volume limit (" + (limit.db === null ? "off" : limit.db + " dB") + ")" : "Volume limit",
    );
    write("limitReceiver", limit ? limit.model + " at " + limit.host : "");
    el("limitDb").value = limit?.db ?? "";
    showLimitHelp();
    show("disableLimit", limit?.db != null);
}

async function saveLimit(db) {
    const previous = savedLimit;
    if (!previous) throw Error("Unlock setup and check the receiver again.");
    if (
        db !== null &&
        !confirm(
            "Enable volume and mute up to " +
                denonLevel(db) +
                " on " +
                previous.model +
                " at " +
                previous.host +
                "?",
        )
    )
        return "";
    display(await api("volume-limit", { previous, db }));
    return db === null ? "Volume and mute disabled." : "Maximum volume saved at " + db + " dB.";
}

function showSetup(data) {
    showVolumeLimit(data);
    const enabled = data.pairing;
    if (enabled === canSetup) return;
    canSetup = enabled;
    if (!canSetup) {
        el("replaceDialog").close("cancel");
        clearPairing();
        discovery.reset();
        el("haSetup").open = false;
    }
    if (!canSetup) {
        chooseServer("", "");
        el("origin").placeholder = "http://192.168.1.20:8123";
    }
}

function selectDevice(kind, item) {
    const field = el(
        { denon: "avrHost", tv: "tvHost", shield: "shieldHost", home_assistant: "origin" }[kind],
    );
    if (item) {
        if (kind === "home_assistant") chooseServer(item.origin, "Found on this Wi-Fi");
        else {
            field.value = item.host;
            if (kind === "denon") el("model").value = item.model;
            field.dispatchEvent(new Event("input"));
        }
    }
    field.closest("details").open = true;
    field.scrollIntoView({ block: "center" });
    field.focus({ preventScroll: true });
}

function openDeviceForm(device) {
    const find = document.querySelector('[data-find="' + device + '"]');
    find.closest("details").open = true;
    if (!pending.has(device)) find.click();
    find.scrollIntoView({ block: "center" });
}

function setupEnrollment() {
    el("limitDb").oninput = showLimitHelp;
    el("unlockLimit").onclick = () => withSetup(() => el("limitDb").focus());
    action("limitForm", "limitResult", "Saving limit...", () => saveLimit(el("limitDb").valueAsNumber));
    action("disableLimit", "limitResult", "Disabling volume and mute...", () => saveLimit(null));
    discovery = devicePicker((device) => api("discover", { device }), selectDevice);

    for (const [device, id] of [
        ["tv", "tv"],
        ["shield", "shield"],
        ["home_assistant", "ha"],
    ]) {
        el(id + "Cancel").onclick = () => cancelPrompt(device);
    }
    el("tvHost").oninput = () => cancelPrompt("tv", { edited: true });
    el("shieldHost").oninput = () => cancelPrompt("shield", { edited: true });
    action("tv", "tvResult", "Approve the pairing request on the LG TV.", async () => {
        if (await pairingRequest("tv", "tv", { host: value("tvHost") }))
            return "TV paired. Connection saved.";
        return undefined;
    });
    action("shieldStart", "shieldResult", "Asking the Shield for a code...", async () => {
        if (!(await pairingRequest("shield", "shield-start", { host: value("shieldHost") })))
            return undefined;
        show("shieldFinish", true);
        el("shieldCode").focus();
        return "Enter the six characters on the TV, then choose Pair Shield.";
    });
    action("shieldFinish", "shieldResult", "Checking the code...", async () => {
        const code = value("shieldCode");
        el("shieldCode").value = "";
        if (await pairingRequest("shield", "shield", { host: value("shieldHost"), code })) {
            return "Shield paired. Connection saved.";
        }
        return undefined;
    });

    chooseServer = bindHomeAssistant(
        (route, form) => pairingRequest("home_assistant", route, form),
        () => cancelPrompt("home_assistant", { edited: true }),
    );
    el("haSetup").ontoggle = () => {
        if (
            canSetup &&
            el("haSetup").open &&
            !el("roomGuide").contains(el("haSetup")) &&
            !current.connected.home_assistant &&
            discovery &&
            !discovery.hasResults("home_assistant")
        )
            el("findHa").click();
    };
}
