/* global action, api, el, saveFile, show, write */
/* exported setupRecording, presentRecording */

function heosStatus(phase, heos) {
    if (!phase) return "This adds a separate status check on the receiver. Track titles stay private.";
    if (!heos || phase === "waiting") return "";
    const last = heos.last;
    if (!last) return phase === "recording" ? "Connecting to HEOS..." : "No HEOS reading received.";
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
        ready: readings + " ready for replay. Download before signing out or closing Media Puck.",
        empty: "No active readings. Check the Denon connection and choose Discard to try again.",
    };
    show("heosOption", !phase);
    write("heosStatus", heosStatus(phase, heos));
    write("recordingState", messages[phase] || "");
    show("recordStart", !phase);
    show("recordFinish", phase === "recording");
    show("recordReview", phase === "ready");
    show("recordDownload", phase === "ready");
    show("recordDiscard", Boolean(phase) && phase !== "busy");
}

function setupRecording() {
    for (const key of ["Start", "Finish", "Discard", "Review", "Download"]) {
        const message =
            key === "Review" ? "Rendering the recorded readings on a separate P4..." : "Updating...";
        action("record" + key, "recordingResult", message, async () => {
            const compare = key === "Start" && el("includeHeos").checked;
            const result = await api("denon-recording", {
                action: compare ? "start-heos" : key.toLowerCase(),
            });
            if (compare) el("includeHeos").checked = false;
            if (key === "Review") {
                saveFile("denon-review.html", result.text, "text/html");
                return "Open the downloaded review to compare readings and save notes. Keep it private.";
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
