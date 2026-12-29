/* global dialFeed, suspendDial, clearPairing, chooseServer, openDeviceForm, sendInput, saveConnection, presentReadings, setupEnrollment, setupInputs, setupRoutes, setupRecording, showDial, showSetup, setupRemoteEditor, setupHandsets */
/* exported dialUpdates, action, api, withSetup, current, display, el, pollState, report, saveFile, show, value, write */

"use strict";
const el = (id) => document.getElementById(id);
const show = (id, visible) => {
    el(id).toggleAttribute("hidden", !visible);
};
const write = (id, value) => {
    const node = el(id);
    if (node.textContent !== value) node.textContent = value;
};
const value = (id) => el(id).value.trim();
let current;

async function api(action, body, signal) {
    let response = await request(action, body, signal);
    while (response.operation) {
        await new Promise((resolve) => {
            setTimeout(resolve, 300);
        });
        response = await request("operation", { ticket: response.operation }, signal);
    }
    return response;
}

async function request(action, body, signal, validator) {
    const headers = { "X-Puck": "1", "X-Puck-Build": document.documentElement.dataset.build };
    // A final remote position may be sent as the tab is hidden or reloaded.
    const options = { headers, signal, keepalive: action === "remote-position", cache: "no-store" };
    if (validator) headers["If-None-Match"] = validator;
    if (body) {
        headers["Content-Type"] = "application/json";
        Object.assign(options, { method: "POST", body: JSON.stringify(body) });
    }
    const response = await fetch("/api/" + action, options);
    if (response.status === 304 && action === "dial") return null;
    const data = await response.json();
    // A reboot ends the session. A wrong setup password also returns 401,
    // but should leave the dashboard and confirmation prompt in place.
    if (
        (response.status === 409 && data.reload) ||
        (response.status === 401 && (action === "state" || action === "dial") && current)
    ) {
        stopUpdates();
        location.reload();
        throw Error("Reconnecting to the puck...");
    }
    if (!response.ok) throw Error(data.error || "Please try again.");
    if (data.dial) data.viewTag = response.headers.get(action === "dial" ? "ETag" : "X-Puck-Dial-Tag");
    return data;
}

function saveFile(name, text, type) {
    const file = new Blob([text], { type });
    const link = document.createElement("a");
    link.download = name;
    link.href = URL.createObjectURL(file);
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

function report(id, message, error = false) {
    write(id, message);
    el(id).classList.toggle("error", error);
}

function action(id, output, wait, task) {
    const control = el(id);
    const isForm = control.tagName === "FORM";
    control.addEventListener(isForm ? "submit" : "click", async (event) => {
        event.preventDefault();
        const button = isForm ? control.querySelector('button[type="submit"]') : control;
        if (button.disabled) return;
        button.disabled = true;
        report(output, wait);
        try {
            const message = await task();
            if (message !== undefined) report(output, message);
        } catch (error) {
            report(output, error.message, true);
        } finally {
            button.disabled = false;
        }
    });
}

const showRoutes = setupRoutes();
const remoteEditor = setupRemoteEditor();
const showHandsets = setupHandsets(remoteEditor.open);
let stateTimer, stateJob;
const dialUpdates = dialFeed(
    (tag, signal) => request("dial", undefined, signal, tag),
    (data) => {
        // A public read cannot grant access to setup. Refresh the full
        // dashboard separately on a change of scope or installed assets.
        if (!current || document.hidden) return;
        const reload =
            current.pairing !== data.pairing ||
            current.dial?.handsets?.revision !== data.dial.handsets.revision;
        if (!data.pairing && current.pairing) {
            current.pairing = false;
            for (const node of document.querySelectorAll("[data-pair]")) node.hidden = true;
            show("endPairing", false);
        }
        const frame = {
            ...data.dial,
            output: current.dial?.output,
            hasSceneHistory: current.dial?.hasSceneHistory,
            colors: current.dial?.colors ?? {},
        };
        const handset = showDial({ ...current, dial: frame });
        current.dial = frame;
        showHandsets(frame, handset);
        if (reload) void pollState();
    },
    () => report("status", "Waiting for the puck to reconnect...", true),
);
function stopUpdates() {
    clearTimeout(stateTimer);
    stateJob?.abort();
    stateJob = undefined;
    dialUpdates.stop();
    suspendDial();
}
document.addEventListener("visibilitychange", () => {
    stopUpdates();
    if (!document.hidden && current) void pollState();
});
async function pollState() {
    if (document.hidden || el("dashboard").hidden) return;
    const previous = current;
    stateJob?.abort();
    const job = new AbortController();
    stateJob = job;
    try {
        const data = await api("state", undefined, job.signal);
        if (stateJob === job && current === previous) display(data);
    } catch {
        if (stateJob !== job) return;
        report("status", "Waiting for the puck to reconnect...", true);
        clearTimeout(stateTimer);
        stateTimer = setTimeout(pollState, 4000);
    } finally {
        if (stateJob === job) stateJob = undefined;
    }
}

function display(data) {
    if (document.hidden) return;
    if (data.dial && !dialUpdates.full(data)) {
        // A delayed full dashboard cannot restore an earlier control,
        // login scope or picture after input has been acknowledged.
        clearTimeout(stateTimer);
        stateTimer = setTimeout(pollState, 300);
        return;
    }
    clearTimeout(stateTimer);
    stateTimer = setTimeout(pollState, data.watch.active ? 1500 : 4000);
    const handset = showDial(data);
    current = data;
    showHandsets(data.dial, handset);
    presentReadings(data);
    showRoutes(data);
    for (const node of document.querySelectorAll("[data-pair]")) node.hidden = !data.pairing;
    showSetup(data);
    remoteEditor.show(data.pairing, data.remoteError, data.readings.denon);
    show("endPairing", data.pairing);
    if (data.pairing) {
        for (const [button, device] of [
            ["Receiver", "denon"],
            ["Tv", "tv"],
            ["Shield", "shield"],
            ["Ha", "home_assistant"],
        ])
            show("forget" + button, Boolean(data.connected[device]));
    }
}

action("refresh", "status", "Reading saved devices...", async () => {
    display(await api("refresh", { manual: true }));
    return "";
});
action("saveSceneReport", "sceneReportStatus", "Preparing report...", async () => {
    const data = await api("scene-history");
    saveFile("scene-report.local.json", JSON.stringify(data, null, 2) + "\n", "application/json");
    const note = data.dropped ? " Earlier events no longer fit in the log." : "";
    return "Downloaded " + data.events.length + (data.events.length === 1 ? " event." : " events.") + note;
});
action("watch", "status", "Updating room watch...", async () => {
    display(await api("watch", { active: !current.watch.active }));
    return "";
});
action("watchCast", "castFeedback", "Updating Cast...", async () => {
    const action = current.cast.active ? "stop" : "start";
    display(await api("cast", { action }));
    return "";
});
action("receiver", "receiverResult", "Checking the model...", async () => {
    const saved = await saveConnection("denon", { host: value("avrHost"), model: value("model") });
    return saved ? "Receiver verified and saved." : "Saved connection kept.";
});
for (const [id, device, output] of [
    ["forgetHa", "home_assistant", "haResult"],
    ["forgetTv", "tv", "tvResult"],
    ["forgetShield", "shield", "shieldResult"],
    ["forgetReceiver", "denon", "receiverResult"],
]) {
    action(id, output, "", async () => {
        if (!confirm("Forget this connection?")) return "";
        await saveConnection("forget", { device }, device);
        clearPairing(device);
        if (device === "home_assistant") {
            chooseServer("", "");
        }
        return "Removed locally. Revoke access separately on the device if needed.";
    });
}

// Equipment setup is available in the running room. A LAN browser needs
// password confirmation before it can see or replace connection details.
let afterConfirmation;
function withSetup(task) {
    if (current.pairing) {
        task();
        return;
    }
    afterConfirmation = task;
    report("pairResult", "");
    el("pairPassword").value = "";
    el("pairNotice").showModal();
    el("pairPassword").focus();
}

for (const retry of document.querySelectorAll("[data-retry]")) {
    retry.onclick = () => withSetup(() => openDeviceForm(el(retry.dataset.retry).dataset.find));
}

el("beginPairing").onclick = () =>
    withSetup(() => {
        el("dialPreview").scrollIntoView({ block: "center" });
        sendInput({ page: "pairing" });
    });
el("cancelPairing").onclick = () => el("pairNotice").close();
el("pairNotice").onclose = () => {
    el("pairPassword").value = "";
    afterConfirmation = undefined;
};
action("pairSession", "pairResult", "Checking password...", async () => {
    const password = el("pairPassword").value;
    el("pairPassword").value = "";
    const state = await api("allow-pairing", { allow: true, password });
    display(state);
    const task = afterConfirmation;
    el("pairNotice").close();
    task?.();
});
action("endPairing", "status", "Locking setup...", async () => {
    display(await api("allow-pairing", { allow: false }));
    return "Setup locked. Saved devices stay connected.";
});

async function dashboard() {
    write("mode", "Connecting to the puck...");
    const data = await api("state");
    show("access", false);
    show("dashboard", true);
    write("mode", "LAN Webmin");
    write("footnote", "Signed in over HTTPS");
    display(data);
}

action("login", "loginResult", "Signing in...", async () => {
    const password = el("pass").value;
    el("pass").value = "";
    await api("login", { password });
    await dashboard();
    return "";
});
action("quit", "status", "Signing out...", async () => {
    stopUpdates();
    try {
        await api("logout", {});
    } catch (error) {
        await pollState();
        throw error;
    }
    location.reload();
});

async function start() {
    try {
        await dashboard();
    } catch {
        show("access", true);
        show("login", true);
        write("mode", "LAN Webmin");
    }
}
setupEnrollment();
setupInputs();
setupRecording();
start();
