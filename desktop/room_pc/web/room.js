/* global clearPairing, chooseServer, openDeviceForm, sendInput, saveConnection, presentReadings, setupEnrollment, setupInputs, setupRoutes, setupRecording, showDial, showSetup, setupRemoteEditor, setupHandsets */
/* exported action, api, withSetup, current, display, el, local, pollState, report, saveFile, show, value, write */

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
const local = location.protocol === "http:";
let current,
    initialized = false;

async function api(action, body, signal) {
    const headers = { "X-Puck": "1", "X-Puck-Build": document.documentElement.dataset.build };
    // A final remote position may be sent as the tab is hidden or reloaded.
    const options = { headers, signal, keepalive: action === "remote-position" };
    if (body) {
        headers["Content-Type"] = "application/json";
        Object.assign(options, { method: "POST", body: JSON.stringify(body) });
    }
    const response = await fetch("/api/" + action, options);
    const data = await response.json();
    if (response.status === 409 && data.reload) {
        location.reload();
        throw Error("Updating Media Puck...");
    }
    if (!response.ok) throw Error(data.error || "Please try again.");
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
let stateTimer;
async function pollState() {
    if (el("dashboard").hidden) return;
    const previous = current;
    try {
        const data = await api("state");
        if (current === previous) display(data);
    } catch {
        if (!local) {
            location.reload();
            return;
        }
        report("status", "Puck unavailable. Reopen Media Puck.", true);
        show("dialPreview", false);
        clearTimeout(stateTimer);
        stateTimer = setTimeout(pollState, 4000);
    }
}

function display(data) {
    clearTimeout(stateTimer);
    stateTimer = setTimeout(pollState, data.watch.active ? 1500 : 4000);
    const handset = showDial(data);
    current = data;
    showHandsets(data.dial, handset);
    show("codeUpdate", Boolean(data.codeUpdate));
    write("codeUpdate", data.codeUpdate ?? "");
    presentReadings(data);
    showRoutes(data);
    for (const node of document.querySelectorAll("[data-pair]")) node.hidden = !(local || data.pairing);
    showSetup(data);
    remoteEditor.show(local || data.pairing, data.remoteError, data.readings.denon);
    show("endPairing", !local && data.pairing);
    if (!local) return;
    show("revokePairing", data.pairing);
    const p = data.profile;
    setSharing(data.share);
    if (!initialized) {
        el("avrHost").value = p.denon.host || "";
        el("model").value = p.denon.model || "";
        el("receiverSetup").open = !p.verified;
        el("tvSetup").open = !p.tv.paired;
        el("tvHost").value = p.tv.host;
        el("shieldHost").value = p.shield.host;
        el("shieldSetup").open = !p.shield.paired;
        write("folderName", p.folder);
        chooseServer(p.ha.origin, p.ha.enrolled ? "Saved server" : "Previous suggestion");
        initialized = true;
    }
    show("forgetReceiver", p.verified);
    show("forgetTv", p.tv.paired);
    show("forgetShield", p.shield.paired);
    show("forgetHa", p.ha.enrolled);
    el("newPassword").placeholder = p.password ? "Blank reuses the saved password" : "10 characters or more";
    el("newPassword").required = !p.password;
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
action("folder", "filesResult", "Opening...", async () => {
    await api("folder", {});
    return "";
});
action("reload", "filesResult", "Checking your settings...", async () => {
    const data = await api("reload", {});
    initialized = false;
    el("sceneInputs").open = false;
    clearPairing();
    display(data);
    return "Settings reloaded. Changes to the Webmin password take effect the next time you share.";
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
    if (local || current.pairing) {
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
        if (!current.dial) {
            el("scan").click();
            return;
        }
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
for (const id of ["endPairing", "revokePairing"]) {
    action(id, "status", "Locking setup...", async () => {
        display(await api("allow-pairing", { allow: false }));
        return "Setup locked. Saved devices stay connected.";
    });
}
action("passwordChange", "shareResult", "Saving password...", async () => {
    const password = el("replacement").value;
    el("replacement").value = "";
    display(await api("password", { password }));
    show("initialPassword", false);
    write("initialValue", "");
    return "Password saved. Other devices must sign in again.";
});

function setSharing(share) {
    show("sharing", share.active);
    show("share", !share.active);
    write("lanState", share.active ? share.subnet || "Sharing" : "Closed");
    el("lanState").classList.toggle("active", share.active);
    write("url", share.url || "");
    write("fingerprint", share.sha256 || "");
}
action("share", "shareResult", "Approve the firewall prompt to share on this network...", async () => {
    const password = el("newPassword").value;
    el("newPassword").value = "";
    if (password && password !== el("initialValue").textContent) {
        show("initialPassword", false);
        write("initialValue", "");
    }
    try {
        display(await api("share", { password }));
    } catch (error) {
        el("lanPanel").scrollIntoView({ block: "center" });
        throw error;
    }
    return "Check the certificate fingerprint here before signing in on the other device.";
});
action("closeLan", "shareResult", "Closing...", async () => {
    display(await api("stop", {}));
    return "LAN Webmin closed.";
});

function shareFromShortcut(data) {
    if (data.share.active) return;
    if (!data.profile.password) {
        el("lanPanel").scrollIntoView({ block: "center" });
        // The first password stays in this tab. Only its verifier is persisted.
        const alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        const bytes = crypto.getRandomValues(new Uint8Array(20));
        const password = Array.from(bytes, (b) => alphabet[b % alphabet.length])
            .join("")
            .match(/.{5}/g)
            .join("-");
        write("initialValue", password);
        show("initialPassword", true);
        el("newPassword").value = password;
    }
    el("share").requestSubmit();
}

async function dashboard(share = false) {
    write("mode", "Connecting to the puck...");
    const data = await api("state");
    show("access", false);
    show("dashboard", true);
    for (const node of document.querySelectorAll("[data-local]")) node.hidden = !local;
    write("mode", local ? "ESP32-P4 | Emulator" : "LAN Webmin");
    write("footnote", local ? "Live equipment | Settings saved locally" : "Signed in over HTTPS");
    write("quit", local ? "Quit Media Puck" : "Sign out");
    display(data);
    if (share) shareFromShortcut(data);
}

action("login", "loginResult", "Signing in...", async () => {
    const password = el("pass").value;
    el("pass").value = "";
    await api("login", { password });
    await dashboard();
    return "";
});
action("quit", "status", "Closing...", async () => {
    await api(local ? "quit" : "logout", {});
    if (!local) {
        location.reload();
        return;
    }
    show("dashboard", false);
    write("mode", "Closed");
    show("access", true);
    el("access").textContent = "Media Puck has closed. You can close this tab.";
});

async function start() {
    const ticket = location.hash.slice(1);
    const share = local && Boolean(ticket) && location.search === "?share";
    if (ticket) history.replaceState(null, "", "/");
    try {
        if (local && ticket) await api("login", { ticket });
        await dashboard(share);
    } catch {
        show("access", true);
        show("login", !local);
        write("mode", local ? "ESP32-P4 | Emulator" : "LAN Webmin");
        if (local) el("access").textContent = "Reopen Media Puck to sign in.";
    }
}
setupEnrollment();
setupInputs();
setupRecording();
start();
