/* global action, api, el, saveFile, show, write */
/* exported setupRecording, presentRecording */

function heosStatus(phase, heos) {
    if (!phase) return "This adds a separate status check on the receiver. Track titles stay private.";
    if (!heos || phase === "waiting") return "";
    const last = heos.last;
    if (phase === "recording" && heos.active === false && last?.state !== "LIMIT")
        return "HEOS stopped after the receiver input changed.";
    if (!last) return phase === "recording" ? "Connecting to HEOS..." : "No HEOS reading received.";
    if (last.state === "LIST_TIMEOUT") return "HEOS did not return the player list.";
    if (last.state === "STATE_TIMEOUT") return "HEOS did not confirm the subscription and playback state.";
    if (last.state === "NO_MATCH") return "No unique HEOS player reported the receiver address.";
    if (last.state === "UNAVAILABLE") return "HEOS unavailable. Receiver readings are independent.";
    if (last.state === "LIMIT") return "HEOS recording limit reached.";
    const source = last.source_id == null ? "" : " | Source " + last.source_id;
    const at = (last.at_ms / 1000).toFixed(1);
    return "Last HEOS change at " + at + " s | " + last.state + source;
}

function presentRecording({ phase, count, seconds, heos } = {}) {
    const readings = count === 1 ? "1 reading" : count + " readings";
    const messages = {
        busy: "Another session is recording the receiver.",
        waiting: "Waiting for the Denon to turn on. " + seconds + " seconds left.",
        recording: readings + " captured. " + seconds + " seconds left. Compare with the Denon INFO screen.",
        ready: readings + " ready. Save before signing out. Recordings expire after 15 minutes.",
        empty: "No active readings. Check the Denon connection and choose Discard to try again.",
    };
    show("heosOption", !phase);
    write("heosStatus", heosStatus(phase, heos));
    write("recordingState", messages[phase] || "");
    show("recordStart", !phase);
    show("recordFinish", phase === "recording");
    show("recordReview", phase === "ready");
    if (phase !== "ready") {
        el("recordingRows").replaceChildren();
        show("recordingReview", false);
    }
    show("recordDownload", phase === "ready");
    show("recordDiscard", Boolean(phase) && phase !== "busy");
}

function review(text) {
    const rows = el("recordingRows");
    rows.replaceChildren();
    for (const line of text.trim().split("\n")) {
        const { at_ms, zone, signal, heos } = JSON.parse(line);
        const tr = document.createElement("tr");
        const input = zone?.on ? zone.input : zone ? "Standby" : "Offline";
        const audio = [signal?.codec, zone?.mode, signal?.rate, heos?.at(-1)?.state]
            .filter(Boolean)
            .join(" / ");
        const video = [signal?.hdmi_in, signal?.hdr_in].filter(Boolean).join(" / ");
        for (const value of [(at_ms / 1000).toFixed(1) + " s", input, audio, video]) {
            const cell = document.createElement("td");
            cell.textContent = value || "-";
            tr.append(cell);
        }
        rows.append(tr);
    }
    show("recordingReview", true);
}

function setupRecording() {
    for (const key of ["Start", "Finish", "Discard", "Review", "Download"]) {
        action("record" + key, "recordingResult", "Updating...", async () => {
            const compare = key === "Start" && el("includeHeos").checked;
            const result = await api("denon-recording", {
                action: compare ? "start-heos" : key === "Review" ? "download" : key.toLowerCase(),
            });
            if (compare) el("includeHeos").checked = false;
            if (key === "Review") {
                review(result.text);
                return "";
            }
            if (key === "Download") {
                saveFile("receiver.local.jsonl", result.text, "application/x-ndjson");
                return "Keep this file private. It includes receiver settings and any HEOS comparison.";
            }
            presentRecording(result);
            return "";
        });
    }
}
