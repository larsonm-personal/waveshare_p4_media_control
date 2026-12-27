/* global byId, dialPreview, settingsEditor */
/* exported bindLan */

// Controls for the virtual PC. The chip owns the clock and credentials.
function bindLan(send, requestSettings, refresh, clock) {
    const bar = byId("admin"),
        account = byId("client"),
        signIn = byId("login");
    const skip = byId("lastSeconds"),
        timer = byId("expires");
    const changeWifi = byId("switchWifi"),
        field = byId("testPassword");
    const certificate = byId("peerCertificate"),
        fingerprint = byId("peerSha256");
    let code,
        lost,
        recovered,
        replay,
        delay = 0;
    const typed = () => account.value === "typed";
    const bytes = () => new TextEncoder().encode(field.value);
    function prompt() {
        field.hidden = byId("passwordHint").hidden = !typed();
        const valid = !typed() || (field.value.length && bytes().length <= 128);
        signIn.disabled = account.disabled || delay > 0 || !valid;
        signIn.textContent = delay ? "Retry in " + delay + " s" : "Sign in";
        field.disabled = account.disabled;
    }
    account.onchange = () => {
        field.value = "";
        prompt();
        if (typed()) field.focus();
    };
    field.oninput = prompt;
    field.onkeydown = (event) => {
        if (event.key === "Enter") signIn.click();
    };
    const request = (line) => send({ kind: "serial", line });
    const edit = byId("editChoices"),
        root = byId("settingsEditor");
    const preview = dialPreview(
        byId("dialPreview"),
        (version, command) => request("input " + version + " " + command),
        clock,
    );
    const previewButton = byId("previewDial");
    let inputVersion;
    function closePreview() {
        preview.close();
        previewButton.textContent = "Preview dial";
    }
    previewButton.onclick = () => {
        if (byId("dialPreview").hidden) requestSettings({ kind: "serial", line: "dial" });
        else closePreview();
    };
    const actions = { pages: "bind", display: "view", scenes: "tile", room: "room", ha: "link" };
    let pendingRead;
    function readHa(section) {
        const line =
            section === "ha-search" ? section + " " + root.querySelector(".haSearch select").value : section;
        return new Promise((resolve) => {
            pendingRead = resolve;
            requestSettings({ kind: "serial", line });
        });
    }
    const editor = settingsEditor(
        root,
        (section, bytes, render) => {
            const action = actions[section];
            requestSettings({ kind: "file", bytes, action: render ? "draft " + action : action });
        },
        () => {
            editor.close();
            const restore = !byId("dialPreview").hidden;
            closePreview();
            refresh();
            if (restore) previewButton.click();
        },
        preview,
    );
    byId("editDisplay").onclick = () => requestSettings({ kind: "serial", line: "display" });
    byId("editPages").onclick = () => requestSettings({ kind: "serial", line: "pages" });
    byId("editHa").onclick = () => requestSettings({ kind: "serial", line: "ha" });
    byId("editRoom").onclick = () => requestSettings({ kind: "serial", line: "room" });
    byId("editScenes").onclick = () => requestSettings({ kind: "serial", line: "scenes" });
    signIn.onclick = () => {
        signIn.disabled = skip.disabled = changeWifi.disabled = account.disabled = field.disabled = true;
        if (typed()) {
            send({ kind: "testPassword", bytes: bytes() });
            field.value = "";
        } else request("login " + account.value);
    };
    byId("stopSharing").onclick = () => request("unplug");
    changeWifi.onchange = () => {
        if (!changeWifi.value) return;
        changeWifi.disabled = true;
        request(changeWifi.value);
        changeWifi.value = "";
    };
    skip.onclick = () => {
        skip.disabled = true;
        request("lastseconds");
    };
    return {
        openSettings(section, value) {
            if (section === "ha-search" || section === "ha-check") {
                pendingRead?.(value);
                pendingRead = undefined;
            } else if (section === "dial") {
                preview.open(value);
                previewButton.textContent = "Hide preview";
            } else if (section === "draft") editor.showDraft(value);
            else {
                if (section === "room" || section === "ha") closePreview();
                editor.open(section, value, readHa);
                if (section === "ha")
                    root.querySelector(".haSearch").append(byId("haNetwork").content.cloneNode(true));
            }
            // A response may arrive before the board returns to the armed state.
            refresh();
        },
        live(commands) {
            preview.live(commands, inputVersion);
        },
        get editing() {
            return !root.hidden;
        },
        controls(stage, ready) {
            const working = stage === "loadingSettings" || stage === "checkingSettings";
            const live = stage === "live";
            const signedIn = stage === "armed" || working;
            byId("stopSharing").hidden = !live;
            if (!signedIn) {
                if (!root.hidden) editor.close();
                pendingRead?.({ failed: true });
                pendingRead = undefined;
            }
            // A read can be cancelled without closing the admin window.
            root.inert = (working || !ready) && !pendingRead;
            root.querySelector("fieldset").inert = Boolean(pendingRead);
            root.querySelector("#previewDraft").inert = Boolean(pendingRead);
            root.querySelector(".primary").inert = Boolean(pendingRead);
            edit.hidden = !signedIn || !root.hidden;
            if (!live && !signedIn && !byId("dialPreview").hidden) closePreview();
            for (const button of edit.querySelectorAll("button")) button.disabled = working || !ready;
            bar.hidden = !live && !signedIn && stage !== "login" && stage !== "signingIn";
            bar.classList.toggle("denied", stage === "login" && Number(code) >= 400);
            byId("identityChoice").hidden = signedIn || live;
            byId("signedIn").hidden = !signedIn;
            certificate.hidden = stage !== "login" || !fingerprint.textContent;
            account.disabled = stage !== "login" || !ready;
            skip.disabled = working || stage === "signingIn" || !ready;
            changeWifi.disabled = skip.disabled && !pendingRead;
            if (bar.hidden) field.value = "";
            prompt();
        },
        event(type, action, value) {
            if (type === "input-version") {
                inputVersion = action === "0" ? undefined : action;
                return true;
            }
            if (type === "input-status") preview.inputResult(Number(action), value);
            if (type === "state" && action === "live") closePreview();
            if (type === "LAN" && action === "opened") {
                code = "";
                delay = 0;
                account.value = "pc";
                lost = recovered = replay = false;
                timer.textContent = "Opening";
                certificate.open = false;
                fingerprint.textContent = "";
            } else if (type === "LAN" && action === "retry") {
                delay = Number(value);
                prompt();
                return true;
            } else if (type === "LAN" && action === "time") {
                const seconds = Number(value);
                timer.textContent = [Math.floor(seconds / 60), seconds % 60]
                    .map((n) => String(n).padStart(2, "0"))
                    .join(":");
                skip.disabled = seconds <= 5;
                return true; // No per-second noise in the activity log.
            } else if (type === "HTTPS") {
                // The virtual PC reports its own TLS peer, never the dial's display value.
                if (action === "certificate") {
                    fingerprint.textContent = /^[A-F0-9]{64}$/.test(value)
                        ? value
                              .match(/.{16}/g)
                              .map((row) => row.match(/.{4}/g).join(" "))
                              .join("\n")
                        : "Unavailable";
                    return true;
                }
                if ((action === "draft" && value === "422") || Object.hasOwn(actions, action)) {
                    editor.result(Number(value));
                    refresh();
                }
                if (action === "login") code = value;
                if (action === "reply") lost = true;
                if (action === "status") recovered = value === "200";
                if (action === "replay") replay = value === "403";
            }
            return false;
        },
        message(stage) {
            switch (stage) {
                case "opening":
                    return "Opening HTTPS on the virtual board...";
                case "login":
                    if (code === "403") return "Guest network refused. Select the admin PC to try again.";
                    if (code === "401")
                        return "Test password refused. Each failed attempt increases the wait up to 10 seconds.";
                    if (code === "429")
                        return "The P4 is limiting sign-ins. Wait for the countdown before trying again.";
                    return "Sign in with the simulated admin account. No personal password is needed.";
                case "signingIn":
                    return "Waiting for the HTTPS sign-in reply...";
                case "armed":
                    return "Choose View only or Allow control on the puck, or edit settings here.";
                case "live":
                    return "Stop sharing closes LAN admin and leaves the dial running.";
                case "closing":
                    return "Closing the HTTPS listener...";
                case "review":
                    if (lost && !recovered)
                        return "Connection lost. Check the pending upload on the dial before retrying.";
            }
            return "";
        },
        get outcome() {
            if (recovered) return "Reply lost. Status check found the upload. No second upload was sent.";
            if (replay) return "The P4 refused a second use of this upload grant (HTTP 403).";
            return "";
        },
        get receipt() {
            return recovered ? "HTTPS status 200" : "HTTPS 202";
        },
    };
}
