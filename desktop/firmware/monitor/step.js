/* global byId */
/* exported bindStep */

// Select the behavior of the loopback receiver. The browser cannot arm a
// step, supply an endpoint or choose a target volume.
function bindStep(writeLine) {
    const controls = byId("trial");
    const buttons = controls.querySelectorAll("button");
    const note = byId("scenarioNote");
    const descriptions = {
        normal: "The receiver reports the new level immediately.",
        remote: "Another remote changes the level during the final check.",
        guard: "Turn down, then immediately turn up during the 1.2-second check to cancel.",
        delayed: "One old reading, then the new level on retry.",
        late: "Two old readings, then the new level after the deadline.",
        lost: "The receiver applies the change, then drops the reply.",
        disconnect: "The link drops during the final check and recovers on the next poll.",
        input: "The receiver switches inputs before readback. The new input is also at -45.5 dB.",
        takeover: "After confirmation another remote sets the volume to -47.0 dB.",
    };
    for (const button of buttons) button.onclick = () => writeLine(button.dataset.scenario);
    let open = false,
        guide;
    return {
        get guide() {
            return guide || "Reading the simulated main zone...";
        },
        enable(ready) {
            controls.disabled = !ready || !open;
        },
        line(text) {
            if (!text.startsWith("STEP ")) return;
            const [scenario, mode, status, level, elapsed] = text.slice(5).split("|");
            open = mode === "open";
            for (const button of buttons)
                button.setAttribute("aria-pressed", String(button.dataset.scenario === scenario));
            note.textContent = descriptions[scenario];
            if (open) {
                guide = status.startsWith("Armed")
                    ? "Turn down or tap -0.5 dB on the dial. Turning up or tapping Cancel disarms it."
                    : "Choose a receiver response, then tap Arm one step at the top of the dial.";
            } else if (status === "Checking") {
                guide =
                    "Turn up now to cancel if the command is still pending. A sent step cannot be undone.";
            } else if (elapsed) {
                const current = level === "--" ? "Waiting for a reading." : "Current level " + level + " dB.";
                guide =
                    status + " (" + elapsed + " from gesture). " + current + " Restart for another trial.";
            } else {
                guide = "Waiting for a fresh main-zone reading.";
            }
        },
        reset() {
            controls.disabled = true;
            open = false;
            guide = "";
            for (const button of buttons) button.removeAttribute("aria-pressed");
            note.textContent = "Waiting for the main zone";
        },
    };
}
