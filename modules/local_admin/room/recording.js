/* global action, api, denonDisplayLevel, denonLevel, el, renderSignal, saveFile, show, write */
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

let recordingId;
function presentRecording({ id, phase, count, seconds, heos } = {}) {
    const changed = id !== recordingId;
    recordingId = id;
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
    if (changed || phase !== "ready") {
        el("recordingRows").replaceChildren();
        el("recordNotes").disabled = true;
        el("recordNotes").onclick = null;
        show("recordingReview", false);
    }
    show("recordReview", phase === "ready" && el("recordingReview").hidden);
    show("recordDownload", phase === "ready");
    show("recordDiscard", Boolean(phase) && phase !== "busy");
}

// Match only explicitly marked INFO notes. Compare in this tab so
// neither a personal note nor the screen observation goes to the puck.
function compareInfo(note, zone, signal) {
    if (!note.startsWith("INFO ")) return "";
    const result = [];
    const seen = new Set();
    for (const part of note.slice(5).split("|")) {
        const split = part.indexOf("=");
        if (split < 0) return "Use field=value for each observation.";
        const key = part.slice(0, split).trim().toLowerCase();
        const value = part.slice(split + 1).trim();
        if (!value) return "Enter a value for each field.";
        if (seen.has(key)) return "Use each field once.";
        seen.add(key);
        if (seen.has("level") && seen.has("db")) return "Use one volume scale per reading.";
        let observed = value,
            actual;
        if (key === "on") actual = zone?.on;
        else if (key === "level") {
            if (!/^\d+(?:\.[05])?$/.test(value) || Number(value) > 98)
                return "Enter level on the 0-98 scale in half steps.";
            observed = Number(value);
            if (zone?.on) actual = denonDisplayLevel(zone.db);
        } else if (["input", "muted", "db", "sound"].includes(key)) {
            if (zone?.on) actual = key === "sound" ? zone.mode : zone[key];
        } else if (
            [
                "codec",
                "channels",
                "rate",
                "hdmi_in",
                "hdmi_out",
                "hdr_in",
                "hdr_out",
                "compression",
                "dynamic_volume",
                "dynamic_eq",
                "loudness",
            ].includes(key)
        ) {
            if (zone?.on) actual = signal?.[key];
        } else return "Unknown INFO field. Check the list of names.";
        if (key === "db") {
            if (!/^[+-]?(?:\d+\.?\d*|\.\d+)$/.test(value) || !Number.isFinite(Number(value)))
                return "Use a number for db.";
            observed = Number(value);
        } else if (["on", "muted", "dynamic_eq", "loudness"].includes(key)) {
            if (!/^(on|off)$/i.test(value)) return "Use on or off for " + key + ".";
            observed = value.toLowerCase() === "on";
        } else if (key === "channels") {
            const channels = value
                .toUpperCase()
                .split(/[,\s]+/)
                .filter(Boolean);
            if (!channels.length || channels.length !== new Set(channels).size)
                return "Enter each channel once.";
            observed = channels.sort().join(",");
            actual = actual?.slice().sort().join(",");
        }
        const missing = actual == null || actual === "";
        const match = String(observed).toLowerCase() === String(actual).toLowerCase();
        const reported = typeof actual === "boolean" ? (actual ? "on" : "off") : actual;
        result.push(
            key + (missing ? " unavailable" : match ? " matches" : " differs (receiver " + reported + ")"),
        );
    }
    return result.join(" / ");
}

function review(text) {
    const rows = el("recordingRows");
    rows.replaceChildren();
    const save = el("recordNotes");
    const entries = [];
    save.disabled = true;
    show("recordReview", false);
    for (const line of text.trim().split("\n")) {
        const { at_ms, read_ms, zone: raw, signal, heos } = JSON.parse(line);
        // Use the receiver replay limit. A late reply cannot confirm
        // standby, a listening mode or the signal at this point.
        const expired = raw && read_ms >= 6000;
        const zone = expired ? undefined : raw;
        const tr = document.createElement("tr");
        const input = expired ? "Expired" : zone?.on ? zone.input : zone ? "Standby" : "Offline";
        const level = [];
        if (zone?.on) {
            if (Number.isFinite(zone.db)) level.push(denonLevel(zone.db));
            if (typeof zone.muted === "boolean") level.push(zone.muted ? "Muted" : "Unmuted");
        }
        const reading = entries.length + 1;
        const time = "#" + reading + " at " + (at_ms / 1000).toFixed(1) + " s";
        for (const value of [time, input, level.join(" / ")]) {
            const cell = document.createElement("td");
            cell.textContent = value || "-";
            tr.append(cell);
        }
        rows.append(tr);
        const field = document.createElement("input");
        field.setAttribute("aria-label", "INFO note for reading " + time);
        field.autocomplete = "off";
        field.placeholder = "Note for #" + reading;
        field.maxLength = 512;
        entries.push({ reading, at_ms, field });
        const verdict = document.createElement("p");
        verdict.setAttribute("role", "status");
        verdict.id = "infoResult" + reading;
        field.setAttribute("aria-describedby", verdict.id);
        field.oninput = () => {
            verdict.textContent = compareInfo(field.value.trim(), zone, signal);
            save.disabled = !entries.some((entry) => entry.field.value.trim());
        };
        const cell = document.createElement("td");
        cell.colSpan = 3;
        const details = document.createElement("dl");
        details.className = "receiver-signal";
        renderSignal(details, zone?.on ? zone.mode : null, zone?.on ? signal : null, heos?.at(-1)?.state);
        cell.append(details, field, verdict);
        const lineNote = document.createElement("tr");
        lineNote.append(cell);
        rows.append(lineNote);
    }
    // Bind notes to the exact JSONL download without copying private telemetry into them.
    save.onclick = async function downloadNotes() {
        const notes = entries
            .map(({ reading, at_ms, field }) => ({ reading, at_ms, note: field.value.trim() }))
            .filter((entry) => entry.note);
        let hash;
        try {
            hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
        } catch {
            if (save.onclick === downloadNotes)
                write("recordingResult", "Cannot save notes. Copy them before leaving this page.");
            return;
        }
        if (save.onclick !== downloadNotes) return;
        const sha256 = Array.from(new Uint8Array(hash), (b) => b.toString(16).padStart(2, "0")).join("");
        saveFile(
            "denon-notes.local.json",
            JSON.stringify({ sha256, notes }, null, 2) + "\n",
            "application/json",
        );
    };
    show("recordingReview", true);
}

function setupRecording() {
    for (const key of ["Start", "Finish", "Discard", "Review", "Download"]) {
        action("record" + key, "recordingResult", "Updating...", async () => {
            const compare = key === "Start" && el("includeHeos").checked;
            const id = recordingId;
            const result = await api("denon-recording", {
                id: key === "Start" ? undefined : id,
                action: compare ? "start-heos" : key === "Review" ? "download" : key.toLowerCase(),
            });
            // A second tab can finish, discard and replace a recording
            // while this response is in flight, even under the same login.
            if (recordingId !== id) return "";
            if ((key === "Review" || key === "Download") && result.id !== id) return "";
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
