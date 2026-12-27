/* global bindDial, bindHid, bindOta, bindRoom, bindStep, bootHistory, byId, canvas, context, decode, paint */

const events = byId("events"),
    bootRows = byId("bootRows");
const boots = bootHistory(bootRows);
const replies = document.querySelectorAll("#receiver button");
const logs = { actions: [], serial: [] };
let worker,
    partial = "",
    ready = false,
    blank = false,
    mode = "actions";
const send = (data) => worker.postMessage(data);
const writeLine = (line) => send({ kind: "serial", line });
// Measure the virtual PC's gesture timeout against the same clock as the P4.
let boardTime = 0;
const peers = byId("ota")
    ? bindOta(send, () => boardTime)
    : byId("trial")
      ? bindStep(writeLine)
      : byId("hid")
        ? bindHid(writeLine)
        : byId("room")
          ? bindRoom(writeLine)
          : null;
const bounded = (n) => Math.max(0, Math.min(465, n));

const { turn, resetRim } = bindDial({
    enabled: () => ready,
    rotate(steps) {
        byId("wheel").textContent = steps > 0 ? "Clockwise" : "Counterclockwise";
        byId("position").textContent = steps > 0 ? "GPIO 20" : "GPIO 21";
        send({ kind: "turn", steps });
    },
    pointer(kind, x, y) {
        if (kind === "down" || kind === "tap") {
            const point = { x: bounded(x), y: bounded(y) };
            byId("touch").textContent = point.x + " x " + point.y;
            send({ kind: "touch", point });
        }
        if (kind !== "down") send({ kind: "touch", point: null });
    },
});

function showLog(scroll = true) {
    bootRows.hidden = mode !== "boots";
    events.hidden = !bootRows.hidden;
    if (mode === "boots") return;
    events.textContent = logs[mode].join("\n");
    if (scroll) events.scrollTop = events.scrollHeight;
}

function serial(chunk) {
    const lines = (partial + chunk).split(/\r?\n/);
    partial = lines.pop();
    for (const line of lines) {
        if (!line) continue;
        boots.read(line);
        if (peers?.line(line)) continue;
        logs.serial.push(line);
        // A switch label can contain "OUTPUT " in the middle of a SWITCH line.
        if (line.startsWith("OTA ") && !/^OTA (preview|monitor) /.test(line)) logs.actions.push(line);
        if (line.startsWith("OUTPUT ")) logs.actions.push(line.slice(7));
    }
    for (const log of Object.values(logs)) if (log.length > 200) log.splice(0, log.length - 200);
    showLog(events.scrollTop + events.clientHeight >= events.scrollHeight - 5);
}

function failed(message) {
    peers?.enable(false);
    for (const button of replies) button.disabled = true;
    ready = false;
    byId("powerCycle").disabled = true;
    worker?.terminate();
    worker = null;
    byId("restart").disabled = false;
    document.body.dataset.error = "true";
    byId("status").textContent = "Stopped";
    byId("guide").textContent = message;
    for (const id of ["less", "more", "pause", "step"]) byId(id).disabled = true;
    byId("serial").click();
}

function update({ data }) {
    if (data.settings) {
        window.roomPc?.save(data.settings);
        return;
    }
    if (data.ms !== undefined) boardTime = data.ms;
    if (data.serial) serial(data.serial);
    if (data.error) {
        failed(data.error);
        return;
    }
    if (data.bootFailed) {
        ready = false;
        context.clearRect(0, 0, canvas.width, canvas.height);
        document.body.dataset.ready = document.body.dataset.paused = "false";
        for (const id of ["pause", "step", "restart", "powerCycle"]) byId(id).disabled = true;
        byId("status").textContent = "Boot failed";
        byId("frames").textContent = "No display";
        byId("time").textContent = "Stopped";
        byId("touch").textContent = "Waiting";
        byId("touch").title = "";
        byId("pulses").textContent = "0 pulses";
        byId("pause").textContent = "Pause";
        byId("guide").textContent = "Neither app can start. Use the serial recovery control below.";
        byId("boots").click();
        peers.bootFailed();
        return;
    }
    if (ready && !data.ready) {
        context.clearRect(0, 0, canvas.width, canvas.height);
        byId("status").textContent = "Booting P4";
        byId("guide").textContent = "Waiting for the display...";
    }
    if (data.pixels) {
        paint(data.pixels);
        blank = !data.pixels.some((byte) => byte !== 0);
    }
    ready = data.ready;
    peers?.enable(ready);
    byId("powerCycle").disabled = !ready || byId("restart").disabled;
    document.body.dataset.ready = String(ready);
    document.body.dataset.paused = String(data.paused);
    byId("frames").textContent = data.frames + (data.frames === 1 ? " frame" : " frames");
    byId("pulses").textContent = data.pulses + (data.pulses === 1 ? " pulse" : " pulses");
    byId("touch").title = data.reads + " touch reports read";
    byId("time").textContent = (data.ms / 1000).toFixed(3) + " s";
    if (!ready) return;
    if (byId("touch").textContent === "Waiting") byId("touch").textContent = "Ready";
    byId("status").textContent = data.paused ? "Board paused" : "Running offline";
    for (const button of replies) button.disabled = false;
    byId("less").disabled = byId("more").disabled = byId("pause").disabled = false;
    byId("step").disabled = !data.paused;
    byId("pause").textContent = data.paused ? "Resume" : "Pause";
    const guide = byId("guide");
    if (data.paused) guide.textContent = "Queue a tap or turn, then advance the board by 125 ms or resume.";
    else if (blank)
        guide.textContent =
            (byId("powerKey").hidden
                ? "Screen off. Tap once to wake."
                : "Display off. Press PWR or tap once to wake.") +
            " Turning the knob wakes the screen and uses the current page.";
    else if (peers?.guide) guide.textContent = peers.guide;
    else if (replies.length)
        guide.textContent =
            "Read only. Try Disc position on Blu-ray or a Cast report on Media player. Reports expire after 6 seconds.";
    else
        guide.textContent =
            "Tap a control on the dial. Turn the rim for volume or to scroll a list. All equipment is simulated.";
}

async function restart(kind = "restart") {
    byId("powerCycle").disabled = true;
    peers?.reset();
    for (const button of replies) button.disabled = true;
    ready = false;
    blank = false;
    partial = "";
    logs.actions.length = logs.serial.length = 0;
    resetRim();
    context.clearRect(0, 0, canvas.width, canvas.height);
    showLog();
    document.body.dataset.ready = document.body.dataset.error = document.body.dataset.paused = "false";
    for (const id of ["less", "more", "pause", "step"]) byId(id).disabled = true;
    byId("wheel").textContent = "Turn knob";
    byId("position").textContent = "Mouse wheel or rim";
    byId("pause").textContent = "Pause";
    byId("frames").textContent = "Starting";
    byId("pulses").textContent = "0 pulses";
    byId("time").textContent = "0.0 s";
    byId("touch").textContent = "Waiting";
    byId("status").textContent = "Booting P4";
    byId("guide").textContent = "Starting the panel and touch controller...";
    try {
        if (worker) {
            // Ignore any queued frames or serial data from the previous boot.
            byId("restart").disabled = true;
            worker.onmessage = ({ data }) => {
                if (data.error) {
                    failed(data.error);
                    return;
                }
                if (!data.restarted) return;
                byId("restart").disabled = false;
                worker.onmessage = update;
            };
            send({ kind });
            return;
        }
        worker = new Worker("data:text/javascript;base64," + byId("engine").textContent.trim(), {
            type: "module",
        });
        worker.onerror = (e) => failed(e.message || "Could not start ESP-EMU.");
        worker.onmessage = update;
        const wasm = decode("wasm"),
            firmware = decode("firmware");
        const observed = await window.roomPc?.restore(firmware, () => {
            if (ready && worker && !byId("restart").disabled) send({ kind: "settings" });
        });
        worker.postMessage({ wasm, firmware, observed, updates: Boolean(byId("ota")) }, [
            wasm.buffer,
            firmware.buffer,
        ]);
    } catch (error) {
        failed(String(error));
    }
}

const tabs = ["actions", "serial", "boots"];
for (const tab of tabs)
    byId(tab).onclick = () => {
        mode = tab;
        for (const id of tabs) byId(id).setAttribute("aria-pressed", id === mode);
        showLog();
    };
for (const button of replies) button.onclick = () => writeLine(button.dataset.reply);
byId("less").onclick = () => turn(-1);
byId("more").onclick = () => turn(1);
byId("restart").onclick = () => restart();
byId("powerCycle").onclick = () => {
    byId("boots").click();
    restart("powerCycle");
};
byId("pause").onclick = () => send({ kind: "pause" });
byId("step").onclick = () => send({ kind: "step" });
byId("clearLog").onclick = () => {
    if (mode === "boots") boots.clear();
    else logs[mode].length = 0;
    showLog();
};
byId("about").onclick = () => byId("info").showModal();
byId("close").onclick = () => byId("info").close();
restart();
