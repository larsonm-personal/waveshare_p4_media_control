/* global bindIrLearning, bindPreview, bindGuide, dialFeed, suspendDial, clearPairing, chooseServer, openDeviceForm, sendInput, saveConnection, forgetConnection, presentReadings, setupEnrollment, setupInputs, setupRoutes, setupRecording, showDial, showSetup, showSavedLinks, setupRemoteEditor, setupHandsets */
/* exported RejectedRequest, dialUpdates, action, api, withSetup, current, display, el, pollState, report, saveFile, show, value, write */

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
let current,
    reconnecting = false,
    connection = 0;
const interrupted = el("interrupted");
interrupted.addEventListener("cancel", (event) => event.preventDefault());

async function api(action, body, signal) {
    const started = connection;
    let response = await request(action, body, signal);
    while (response.operation) {
        await new Promise((resolve) => {
            setTimeout(resolve, 300);
        });
        if (connection !== started) throw Error("The connection changed. Check the result.");
        response = await request("operation", { ticket: response.operation }, signal);
    }
    return response;
}

// Bound both response headers and the body. Even a late implementation
// of abort cannot resume work, process an old 401 or repaint the panel.
async function bounded(signal, run, timeout = 6000) {
    const job = new AbortController();
    const stop = () => job.abort();
    if (signal?.aborted) throw Error("Read cancelled.");
    signal?.addEventListener("abort", stop, { once: true });
    const timer = setTimeout(stop, timeout);
    try {
        const expired = new Promise((_, reject) => {
            job.signal.addEventListener(
                "abort",
                () => reject(Error("Puck did not reply. Check the result before trying again.")),
                { once: true },
            );
        });
        return await Promise.race([run(job.signal), expired]);
    } finally {
        clearTimeout(timer);
        signal?.removeEventListener("abort", stop);
    }
}

class RejectedRequest extends Error {}
async function request(action, body, signal, validator) {
    if (reconnecting && action !== "state") throw Error("Waiting for a fresh reading.");
    // Setup also submits reads as POSTs. Bound each exchange separately.
    // A long pairing operation can keep returning its ticket while it waits.
    const started = connection;
    try {
        return await bounded(
            signal,
            (guard) => exchange(action, body, guard, validator),
            action === "firmware-image" ? 25000 : 6000,
        );
    } catch (error) {
        // A missing reply is ambiguous. Retire queued gestures and release
        // events until a fresh dashboard has replaced the old controls.
        if (
            (action === "input" || action === "shield-text") &&
            !(error instanceof RejectedRequest) &&
            started === connection &&
            !document.hidden
        )
            waitForState(1500);
        throw error;
    }
}

async function exchange(action, body, signal, validator) {
    const started = connection;
    const headers = { "X-Puck": "1", "X-Puck-Build": document.documentElement.dataset.build };
    // A final remote position may be sent as the tab is hidden or reloaded.
    const options = { headers, signal, keepalive: action === "remote-position", cache: "no-store" };
    if (validator) headers["If-None-Match"] = validator;
    if (action === "firmware-image") {
        headers["Content-Type"] = "application/octet-stream";
        headers["X-Puck-Transfer"] = body.transfer;
        headers["X-Puck-Offset"] = String(body.offset);
        Object.assign(options, { method: "POST", body: body.bytes });
    } else if (body) {
        headers["Content-Type"] = "application/json";
        Object.assign(options, { method: "POST", body: JSON.stringify(body) });
    }
    const response = await fetch("/api/" + action, options);
    if (signal.aborted || started !== connection) throw Error("The connection changed. Check the result.");
    if (response.status === 304 && action === "dial") return null;
    const data = await response.json();
    if (signal.aborted || started !== connection) throw Error("The connection changed. Check the result.");
    // A reboot ends the session. A wrong setup password also returns 401,
    // but should leave the dashboard and confirmation prompt in place.
    if (
        (response.status === 409 && data.reload) ||
        (response.status === 401 &&
            (action === "state" ||
                action === "dial" ||
                action === "shield-text" ||
                action === "recovery" ||
                action.startsWith("scene-preview/") ||
                action === "scene-inputs" ||
                action === "operation") &&
            !el("dashboard").hidden)
    ) {
        stopUpdates();
        location.reload();
        throw Error("Reconnecting to the puck...");
    }
    if (!response.ok) throw new RejectedRequest(data.error || "Please try again.");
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

const toolsButton = el("roomTools");
toolsButton.onclick = () => {
    const open = el("roomOptions").hidden;
    show("roomOptions", open);
    toolsButton.setAttribute("aria-expanded", String(open));
};
const guide = bindGuide();
const irLearning = bindIrLearning();
const scenePreview = bindPreview();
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
            showSavedLinks(current);
            guide.update(current);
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
        scenePreview.update(false);
        showHandsets(frame, handset);
        if (reload) void pollState();
    },
    () => waitForState(1500),
);
const recoveryDialog = el("recoveryDialog");
let recoveryRead;
function closeRecovery() {
    recoveryRead?.abort();
    recoveryRead = undefined;
    recoveryDialog.close();
    write("recoveryStatus", "");
    el("recoveryEvents").replaceChildren();
    el("recoveryCounts").replaceChildren();
    el("downloadRecovery").disabled = true;
}

function presentRecovery(data) {
    write(
        "recoveryStatus",
        "Uptime " +
            data.uptimeMs +
            " ms. Earlier rows lost: " +
            data.overwritten +
            ". Webmin retries: " +
            data.listenerRetries +
            ". Retained rows: " +
            data.events.length +
            ".",
    );
    function row(text) {
        const item = document.createElement("li");
        item.textContent = text;
        return item;
    }
    el("recoveryEvents").replaceChildren(
        ...data.events
            .slice()
            .reverse()
            .map((e) => row(e.ms + " ms / " + e.source + " / " + e.state)),
    );
    el("recoveryCounts").replaceChildren(
        ...data.workers.map((w) =>
            row(
                w.worker +
                    ": " +
                    w.queued +
                    " queued, " +
                    w.reports +
                    " reports (" +
                    w.uncertain +
                    " uncertain, " +
                    w.rejected +
                    " rejected), " +
                    w.changes +
                    " changes",
            ),
        ),
    );
}

async function readRecovery(download) {
    recoveryRead?.abort();
    const job = new AbortController();
    recoveryRead = job;
    el("downloadRecovery").disabled = true;
    write("recoveryStatus", "Reading history...");
    try {
        const data = await request("recovery", undefined, job.signal);
        if (job.signal.aborted || !recoveryDialog.open) return;
        presentRecovery(data);
        el("downloadRecovery").disabled = false;
        if (download)
            saveFile("recovery.local.json", JSON.stringify(data, null, 2) + "\n", "application/json");
    } catch {
        if (job.signal.aborted || !recoveryDialog.open) return;
        closeRecovery();
        waitForState(0);
    }
}

el("openRecovery").onclick = () => {
    recoveryDialog.showModal();
    readRecovery(false);
};
el("downloadRecovery").onclick = () => readRecovery(true);
el("closeRecovery").onclick = closeRecovery;
recoveryDialog.addEventListener("close", () => {
    if (!recoveryDialog.open) closeRecovery();
});

function stopUpdates() {
    reportToMonitor(null);
    closeRecovery();
    clearTimeout(stateTimer);
    stateJob?.abort();
    stateJob = undefined;
    dialUpdates.stop();
    suspendDial();
    scenePreview.close();
}
function waitForState(delay) {
    stopUpdates();
    if (!reconnecting) {
        ++connection;
        reconnecting = true;
        interrupted.showModal();
    }
    if (!document.hidden) stateTimer = setTimeout(pollState, delay);
}
document.addEventListener("visibilitychange", () => {
    stopUpdates();
    // The first authenticated reply can arrive in a background tab,
    // before display() has ever published a current frame.
    if (!document.hidden && !el("dashboard").hidden) waitForState(0);
});
async function pollState() {
    if (document.hidden || el("dashboard").hidden || stateJob) return;
    clearTimeout(stateTimer);
    const previous = current;
    const job = new AbortController();
    stateJob = job;
    try {
        const data = await api("state", undefined, job.signal);
        if (stateJob === job && current === previous) display(data, true);
    } catch {
        if (stateJob !== job) return;
        waitForState(4000);
    } finally {
        if (stateJob === job) stateJob = undefined;
    }
}

// One-way display data for the isolated monitor. Never forward the profile,
// credentials, commands, setup forms or the complete dashboard.
function reportToMonitor(data) {
    if (
        typeof window === "undefined" ||
        window.parent === window ||
        window.location?.origin !== "https://127.0.0.1:18445"
    )
        return;
    const send = (reading) =>
        window.parent.postMessage({ type: "puck-reading", reading }, "http://127.0.0.1:18444");
    if (!data) {
        send(null);
        return;
    }
    const { denon, shield, tv, cast, home_assistant: ha } = data.readings;
    const status = (item) => (item?.stale ? "stale" : !item || item.error ? "missing" : "read");
    const heos = data.denonRecording?.heos;
    send({
        watching: data.watch.active,
        denon: {
            status: status(denon),
            on: denon?.on,
            muted: denon?.muted,
            db: denon?.db,
            input: denon?.input,
            codec: denon?.signal?.codec,
        },
        tv: { status: status(tv), on: tv?.on, app: tv?.app_id },
        shield: { status: status(shield), on: shield?.on, app: shield?.app_id },
        cast: {
            status: cast?.playback ? status(cast) : "missing",
            state: cast?.playback?.state,
            ms: cast?.playback?.position_ms,
        },
        heos: {
            status: heos?.health === "observing" ? status(heos.last) : "missing",
            state: heos?.last?.state,
            ms: heos?.last?.position_ms,
        },
        assistant: {
            status: status(ha),
            roles: (data.health?.switches ?? []).map(({ label, state }) => ({ label, state })),
        },
    });
}
function display(data, fresh = false) {
    if (document.hidden || (reconnecting && !fresh)) return;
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
    scenePreview.update(true);
    showHandsets(data.dial, handset);
    presentReadings(data);
    reportToMonitor(data);
    showRoutes(data);
    for (const node of document.querySelectorAll("[data-pair]")) node.hidden = !data.pairing;
    showSetup(data);
    showSavedLinks(data);
    guide.update(data);
    irLearning(data);
    remoteEditor.show(data.pairing, data.remoteError, data.readings.denon);
    show("endPairing", data.pairing);
    if (data.pairing) {
        for (const [button, device] of [
            ["Receiver", "denon"],
            ["Tv", "tv"],
            ["Shield", "shield"],
            ["Ha", "home_assistant"],
        ])
            show(
                "forget" + button,
                Boolean(
                    data.connected[device] || (device === "home_assistant" && data.profile?.ha?.enrolled),
                ),
            );
    }
    if (reconnecting) {
        reconnecting = false;
        interrupted.close();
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
    const action = current.dial.casting ? "stop" : "start";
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
        if (!(await forgetConnection(device))) return "";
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
    // Even reopening the same action creates a different prompt.
    afterConfirmation = { task };
    write("cancelPairing", "Cancel");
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
    if (el("pairNotice").open) return;
    el("pairPassword").value = "";
    afterConfirmation = undefined;
};
action("pairSession", "pairResult", "Checking password...", async () => {
    const prompt = afterConfirmation;
    const dialog = el("pairNotice");
    const active = () => dialog.open && prompt === afterConfirmation;
    if (!prompt || !active()) return;
    const password = el("pairPassword").value;
    el("pairPassword").value = "";
    write("cancelPairing", "Skip action");
    let state;
    try {
        state = await api("allow-pairing", { allow: true, password });
    } catch (error) {
        if (active()) {
            write("cancelPairing", "Cancel");
            throw error;
        }
        return;
    }
    // The puck may already have accepted the password. Refresh its
    // actual setup state without running a dismissed or replacement task.
    if (!active()) {
        await pollState();
        return;
    }
    display(state);
    dialog.close();
    if (state === current && state.pairing) prompt.task();
    else report("status", "Check setup and choose the action again.", true);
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
