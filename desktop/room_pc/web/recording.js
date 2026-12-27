/* global action, api, saveFile, show, write */
/* exported setupRecording, presentRecording */

function presentRecording({ phase, count, seconds } = {}) {
    const readings = count === 1 ? "1 reading" : count + " readings";
    const messages = {
        busy: "Another session is recording the receiver.",
        waiting: "Waiting for the Denon to turn on. " + seconds + " seconds left.",
        recording: readings + " captured. " + seconds + " seconds left. Compare with the Denon INFO screen.",
        ready: readings + " ready for replay. Download before signing out or closing Media Puck.",
        empty: "No active readings. Check the Denon connection and choose Discard to try again.",
    };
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
            const result = await api("denon-recording", { action: key.toLowerCase() });
            if (key === "Review") {
                saveFile("denon-review.html", result.text, "text/html");
                return "Open the downloaded review to compare readings and save notes. Keep it private.";
            }
            if (key === "Download") {
                saveFile("receiver.local.jsonl", result.text, "application/x-ndjson");
                return "Keep this file private. It includes input aliases, formats, mute and volume.";
            }
            presentRecording(result);
            return "";
        });
    }
}
