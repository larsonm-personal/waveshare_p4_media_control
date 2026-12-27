/* global busy, byId, send, turn */
/* exported describe */

const hints = {
    Home: "Tap the center to pause or play. Drag the metal rim or use your mouse wheel to adjust the level.",
    Keypad: "Tap the arrows or OK to light a key. Play / Pause and skip control the sample. Back and Home go to the player. Done returns to the dial.",
    Scenes: "Tap a source to switch. The center turns the room off. Settings is at the bottom.",
    Settings: "Drag up or turn the rim to scroll. Tap a row to change it. Changes last until you restart.",
    Dark: "The first tap wakes the display without activating a button. A knob turn wakes it and still counts.",
};

const events = byId("events");
let tickTimer;
const historyLines = [];
byId("activity").hidden = byId("testHelp").hidden = false;
const testSwitch = byId("testSwitch"),
    testMode = byId("testMode");
byId("retryTest").onclick = () => send("f " + testSwitch.value + " " + testMode.value);
byId("clearLog").onclick = () => {
    historyLines.length = 0;
    events.textContent = "";
};

function describe(state, _heap, lines, switches) {
    if (switches) {
        testSwitch.replaceChildren(
            ...switches.map((item) => new Option(item.label, item.slot, false, item.selected)),
        );
        if (!switches.length) testSwitch.add(new Option("None", ""));
        testMode.value = "stuck";
    }
    // Show only the firmware's UART messages, even across repeated frames.
    if (lines.length) {
        const follow = events.scrollHeight - events.clientHeight - events.scrollTop < 4;
        historyLines.push(...lines);
        if (historyLines.length > 200) historyLines.splice(0, historyLines.length - 200);
        events.textContent = historyLines.join("\n");
        if (follow) events.scrollTop = events.scrollHeight;
    }
    const [, view, source, db, playing, muted, first, phase, navigation] = state.split(" ");
    // Keep the clock going through taps and turns. Skip busy ticks instead
    // of queuing work behind a slow frame.
    const ticking = phase !== "ready" && phase !== "failed";
    const pending = ticking && phase !== "preview";
    const adjusting = phase === "volume";
    if (ticking && !tickTimer) {
        tickTimer = setInterval(() => {
            if (!busy) send("w");
        }, 125);
    } else if (!ticking && tickTimer) {
        clearInterval(tickTimer);
        tickTimer = undefined;
    }
    const offline = source === "Offline",
        reading = phase === "reading";
    testSwitch.disabled =
        testMode.disabled =
        byId("retryTest").disabled =
            offline || pending || !testSwitch.value;
    byId("connection").textContent = offline ? "Reconnect" : "Disconnect";
    byId("remoteInput").disabled = !offline && (source === "Off" || pending);
    const scrolling = view === "Settings",
        off = source === "Off";
    byId("title").textContent =
        view === "Home"
            ? offline
                ? "Disconnected"
                : pending && !adjusting && off
                  ? "Switching"
                  : source
            : view === "Dark"
              ? "Screen off"
              : view;
    byId("remote").hidden = view !== "Keypad" && (view !== "Home" || navigation !== "1");
    byId("pad").textContent = view === "Keypad" ? "Return to dial" : "Player keypad";
    const playback = playing === "1" ? "Playing" : "Paused";
    const detail = view === "Home" ? playback : source + "  |  " + playback;
    byId("subtitle").textContent = offline
        ? "Room controls paused"
        : reading
          ? "Waiting for a fresh reading"
          : phase === "failed"
            ? "Scene timed out"
            : adjusting
              ? "Checking receiver volume"
              : phase === "lead"
                ? "Waiting before standby"
                : pending
                  ? "Changing scene"
                  : source === "Unknown"
                    ? "Room state unknown"
                    : source === "Receiver"
                      ? "No confirmed player"
                      : off
                        ? "Room off"
                        : detail + (muted === "1" ? "  |  Muted" : "");
    byId("label").textContent = scrolling ? "Scroll" : "Volume";
    byId("unit").textContent = scrolling ? "1 row per step" : "0.5 dB per step";
    byId("reading").textContent = scrolling
        ? "Rows " + (Number(first) + 1) + "-" + (Number(first) + 4)
        : db === "--"
          ? "-"
          : db + " dB";
    byId("less").textContent = scrolling ? "" : "-";
    byId("more").textContent = scrolling ? "" : "+";
    byId("less").disabled = byId("more").disabled =
        db === "--" && !adjusting && !scrolling && view !== "Dark";
    byId("handheld").disabled = byId("dropLevel").disabled = db === "--" && !adjusting;
    byId("guide").textContent = offline
        ? "Try Next input on the remote, then Reconnect. The dial will read the room without applying a scene."
        : pending && !reading && view === "Scenes"
          ? "Tap a source to replace the pending scene."
          : view === "Home" && off
            ? "Tap Scenes to choose a source."
            : hints[view];
}

byId("pad").onclick = () => send("r");
byId("connection").onclick = () => send("n");
byId("remoteInput").onclick = () => send("i");
byId("handheld").onclick = () => send("h");
byId("dropLevel").onclick = () => send("l");
byId("less").onclick = () => turn(-1);
byId("more").onclick = () => turn(1);
