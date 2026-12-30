/* global dialPreview, settingsEditor */

// Browser client for the temporary HTTPS listener. Credentials and the
// single write grant live only for this page. Approval stays on the puck.
"use strict";
const element = (id) => document.getElementById(id);
const login = element("login"),
    password = element("password"),
    signIn = login.querySelector("button");
const transfer = element("transfer"),
    message = element("message");
const edit = element("editChoices");
let session,
    grant,
    retryAt = 0,
    busy = false;
const preview = dialPreview(element("dialPreview"), async (version, command) => {
    const headers = { "X-Puck-Session": session, "X-Puck-Input": version, "X-Puck-Gesture": command };
    let status = 0,
        nextTag;
    try {
        const response = await fetch("/api/live", {
            method: "POST",
            headers,
            redirect: "error",
            signal: AbortSignal.timeout(4000),
        });
        status = response.status;
        nextTag = response.headers.get("X-Puck-Input");
    } catch {
        /* Never replay an input after a lost reply. */
    }
    if (session) preview.inputResult(status, nextTag);
});
const previewButton = element("previewDial");
function closePreview() {
    preview.close();
    previewButton.textContent = "Preview dial";
}
previewButton.onclick = async () => {
    if (!element("dialPreview").hidden) {
        closePreview();
        return;
    }
    previewButton.disabled = true;
    try {
        const response = await fetch("/api/dial", {
            headers: { "X-Puck-Session": session },
            redirect: "error",
            signal: AbortSignal.timeout(6000),
        });
        if (!response.ok) throw Error();
        const pages = await response.json();
        if (session && grant && !edit.hidden) {
            preview.open(pages);
            previewButton.textContent = "Hide preview";
        }
    } catch {
        if (session) say("Cannot read the preview. Check LAN admin on the dial.", true);
    } finally {
        previewButton.disabled = false;
    }
};
// The physical dial starts sharing. Conditional reads never send input.
element("watchDial").onclick = async () => {
    closePreview();
    edit.hidden = transfer.hidden = true;
    say("Choose View only or Allow control on the puck. Sharing ends this editing session.");
    let tag;
    while (session) {
        const headers = { "X-Puck-Session": session };
        if (tag) headers["If-None-Match"] = tag;
        try {
            const response = await fetch("/api/live", {
                headers,
                redirect: "error",
                signal: AbortSignal.timeout(6000),
            });
            if (response.status === 200) {
                const commands = await response.json();
                if (!session) return;
                tag = response.headers.get("ETag");
                preview.live(commands, response.headers.get("X-Puck-Input"));
                say("Tap Stop at the top of the puck to end sharing.");
            } else if (response.status === 204 && !tag) {
                // Let the user return to setup before sharing starts.
                edit.hidden = transfer.hidden = false;
                say("Choose View only or Allow control on the puck, then Watch dial.");
                return;
            } else if (response.status !== 304) throw Error();
        } catch {
            if (session) {
                finish();
                say("Live view ended. Reopen LAN admin to connect again.");
            }
            return;
        }
        await new Promise((resolve) => {
            setTimeout(resolve, 250);
        });
    }
};

const editor = settingsEditor(
    element("settingsEditor"),
    submitSettings,
    () => {
        editor.close();
        const restore = !element("dialPreview").hidden;
        closePreview();
        transfer.hidden = edit.hidden = false;
        if (restore) previewButton.click();
        say("Edit the display, change page buttons or upload signed firmware.");
    },
    preview,
);
const deadline = performance.now() + Number(document.body.dataset.seconds) * 1000;

function say(text, warning = false) {
    message.textContent = text;
    message.classList.toggle("warning", warning);
}

const clock = setInterval(tick, 250);
function tick() {
    const now = performance.now();
    const left = Math.max(0, Math.ceil((deadline - now) / 1000));
    element("remaining").setAttribute("stroke-dashoffset", 3600 - left);
    element("expires").textContent = [Math.floor(left / 60), left % 60]
        .map((n) => String(n).padStart(2, "0"))
        .join(":");
    const wait = Math.ceil((retryAt - now) / 1000);
    signIn.disabled = busy || wait > 0 || !left;
    signIn.textContent = wait > 0 ? "Retry in " + wait + " s" : busy ? "Signing in..." : "Sign in";
    if (!left) {
        clearInterval(clock);
        password.value = "";
        session = grant = undefined;
        closePreview();
        editor.close();
        login.hidden = transfer.hidden = edit.hidden = true;
        say("Access expired. Reopen LAN admin on the dial.", true);
    }
}

tick();

login.onsubmit = async (event) => {
    event.preventDefault();
    if (signIn.disabled) return;
    const body = new TextEncoder().encode(password.value);
    if (body.length > 128) {
        say("Use at most 128 bytes for the password.", true);
        return;
    }
    busy = password.disabled = true;
    password.value = "";
    tick();
    try {
        const response = await fetch("/api/session", {
            method: "POST",
            body,
            redirect: "error",
            signal: AbortSignal.timeout(6000),
        });
        if (response.status === 401 || response.status === 429) {
            retryAt = performance.now() + 1000 * Number(response.headers.get("Retry-After") || 1);
            say(
                response.status === 401
                    ? "Password refused. Try again after the countdown."
                    : "Please wait before trying again.",
                true,
            );
            return;
        }
        if (!response.ok) {
            say("Sign-in unavailable. Check LAN admin on the dial.", true);
            return;
        }
        const authorization = await response.json();
        if (performance.now() >= deadline) return;
        ({ session, grant } = authorization);
        login.hidden = true;
        transfer.hidden = edit.hidden = false;
        say("Choose one change. Review and approve it on the dial.");
    } catch {
        say("Cannot reach the puck. Check LAN admin on the dial.", true);
    } finally {
        body.fill(0);
        busy = password.disabled = false;
        tick();
    }
};

element("editDisplay").onclick = () => readSettings("display");
element("editPages").onclick = () => readSettings("pages");
element("editHa").onclick = () => readSettings("ha");
element("editRoom").onclick = () => readSettings("room");
element("editScenes").onclick = () => readSettings("scenes");

async function readSection(section) {
    const owner = session;
    const response = await fetch("/api/" + section, {
        headers: { "X-Puck-Session": owner },
        redirect: "error",
        signal: AbortSignal.timeout(6000),
    });
    if (!response.ok) throw Error();
    const value = await response.json();
    if (!owner || owner !== session) throw Error();
    return value;
}

async function readSettings(section) {
    if (!grant) return;
    edit.hidden = transfer.hidden = true;
    say("Reading settings from the puck...");
    try {
        const value = await readSection(section);
        if (!session) return;
        if (section === "room" || section === "ha") closePreview();
        editor.open(section, value, readSection);
        say("Your changes need approval on the dial.");
    } catch {
        if (!session) return;
        say("Cannot read settings. Check LAN admin on the dial.", true);
        edit.hidden = transfer.hidden = false;
    }
}

function finish() {
    clearInterval(clock);
    closePreview();
    session = grant = undefined;
    edit.hidden = transfer.hidden = element("expires").parentElement.hidden = true;
    editor.close();
}

async function submitSettings(section, body, render) {
    if (!grant) return;
    const headers = { "X-Puck-Session": session, "X-Puck-Upload": grant, "Content-Type": "application/json" };
    try {
        const path = render ? "/api/preview/" : "/api/";
        const response = await fetch(path + section, { method: "POST", headers, body, redirect: "error" });
        if (!session) return;
        if (render && response.status === 200) {
            editor.showDraft(await response.json());
            return;
        }
        if (response.status === 422 || response.status === 200) {
            editor.result(response.status);
            return;
        }
        if (response.status !== 202) throw Error();
        say("Review the change on the puck. Apply saves your settings and restarts the puck.");
    } catch {
        if (render && session) {
            editor.result(0);
            say("Preview unavailable. Check LAN admin on the dial.", true);
            return;
        }
        say("Check the dial before trying again. The request may have arrived.", true);
    } finally {
        if (section === "ha") body.fill(0);
    }
    finish();
}

function review(data) {
    if (data.verification !== "pending") throw Error();
    element("current").textContent = data.current.version;
    element("currentId").textContent = data.current.build;
    element("next").textContent = data.proposed.version;
    element("nextId").textContent = data.proposed.build;
    element("change").textContent = data.proposed.summary;
    element("identity").textContent = [
        data.board,
        data.channel,
        data.proposed.built,
        data.bytes + " bytes",
    ].join(" | ");
    element("digest").textContent = "SHA-256 " + data.sha256;
    element("review").hidden = false;
    say("Signature check pending. Compare the builds and approve or cancel on the dial.", true);
}

transfer.onsubmit = async (event) => {
    event.preventDefault();
    const file = element("file").files[0];
    if (!grant || !file) return;
    if (!file.size || file.size > 6 * 1024 * 1024) {
        say("Choose a nonempty firmware file up to 6 MiB.", true);
        return;
    }
    const headers = {
        "X-Puck-Session": session,
        "X-Puck-Upload": grant,
        "Content-Type": "application/octet-stream",
    };
    grant = undefined;
    closePreview();
    edit.hidden = true;
    transfer.querySelector("button").disabled = element("file").disabled = true;
    transfer.querySelector("progress").hidden = false;
    say("Uploading firmware...");
    try {
        let response;
        try {
            response = await fetch("/api/firmware", {
                method: "POST",
                headers,
                body: file,
                redirect: "error",
            });
        } catch {
            // A missing reply may still mean a successful upload. Never retry the write.
            response = await fetch("/api/firmware", {
                headers: { "X-Puck-Session": session },
                redirect: "error",
                signal: AbortSignal.timeout(6000),
            });
        }
        if (!response.ok) throw Error();
        review(await response.json());
    } catch {
        say("Check the dial for a pending update before starting a new session.", true);
    } finally {
        finish();
    }
};
