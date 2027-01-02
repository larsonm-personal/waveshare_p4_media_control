/* global byId, bindDial, paint, usbEditor, roomPanel, sessionPanel */
"use strict";
const socket = new WebSocket("ws://" + location.host + "/panel");
socket.binaryType = "arraybuffer";
const send = (message) => {
    if (socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
};
const usb = usbEditor(send);
const rack = roomPanel(send);
const sessions = sessionPanel(send);
document.querySelector("aside").addEventListener("wheel", (event) => {
    if (document.body.classList.contains("virtual")) event.stopPropagation();
});
const equipment = byId("equipment");
const devices = byId("devices");
const token = byId("token");
let promptId, ticker, hideToken;
function clearToken() {
    clearTimeout(hideToken);
    token.textContent = "";
    byId("showToken").textContent = "Show Home Assistant token";
}
function requestSetup(action) {
    send({ type: "equipment", action, prompt: promptId });
}
function monitorEquipment(active) {
    clearInterval(ticker);
    rack.connect(active);
    if (!active) {
        clearToken();
        byId("playerCode").hidden = true;
        byId("playerCode").textContent = "";
        byId("tvPrompt").hidden = true;
        return;
    }
    function poll() {
        requestSetup("pairing");
        requestSetup("observe");
    }
    poll();
    ticker = setInterval(poll, 1000);
}
for (const action of ["approve", "decline"]) byId(action).onclick = () => requestSetup(action);
devices.ontoggle = () => {
    if (!devices.open) clearToken();
    else requestSetup("observe");
};
byId("showToken").onclick = () => {
    if (token.textContent) clearToken();
    else requestSetup("token");
};
function showEquipment(message) {
    if (equipment.hidden) return;
    if (message.token) {
        if (!devices.open) return;
        token.textContent = message.token;
        byId("showToken").textContent = "Hide token";
        clearTimeout(hideToken);
        hideToken = setTimeout(clearToken, 30000);
    } else if (message.snapshot) {
        rack.update(message.snapshot, message.accepted);
    } else {
        promptId = message.pending;
        byId("tvPrompt").hidden = !promptId;
        byId("playerCode").hidden = !message.code;
        byId("playerCode").textContent = message.code ? "Shield code  " + message.code.toUpperCase() : "";
    }
}
const statusLine = byId("status");
const web = byId("web");
const log = byId("events");
const lines = [];
const { resetRim } = bindDial({
    panelWheel: true,
    pointer(kind, x, y) {
        if (kind === "down" || kind === "tap") send({ type: "touch", x, y });
        if (kind !== "down") send({ type: "release" });
    },
    rotate: (steps) => send({ type: "turn", steps }),
    enabled: () => socket.readyState === WebSocket.OPEN,
});
socket.onmessage = (event) => {
    if (event.data instanceof ArrayBuffer) {
        paint(new Uint8Array(event.data));
        return;
    }
    const message = JSON.parse(event.data);
    if (message.type === "equipment") showEquipment(message);
    if (message.type === "session") sessions.receive(message);
    if (message.type === "usb") usb.load(message);
    if (message.type === "output") {
        lines.push(message.line);
        if (lines.length > 160) lines.shift();
        log.textContent = lines.join("\n");
        log.scrollTop = log.scrollHeight;
    }
    if (message.type === "status") {
        if (message.virtual) {
            document.body.classList.add("virtual");
            equipment.hidden = false;
            sessions.enable(!message.starting);
            byId("phone").hidden = false;
            monitorEquipment(!message.starting && Boolean(message.url));
            document.title = "Virtual room | Media puck";
            byId("guide").textContent =
                "Scroll the screen to swipe or the rim to turn. Tap the password line in Network info to reveal it.";
            byId("mode").textContent = "Virtual room";
            byId("share").hidden = true;
            byId("reset").hidden = false;
            byId("reset").disabled = message.starting;
            byId("room").hidden = false;
            byId("workspace").textContent = message.workspace ?? "Preparing...";
            if (message.starting) {
                lines.length = 0;
                log.textContent = "";
                paint(new Uint8Array(466 * 466 * 2));
            }
        }
        statusLine.textContent = message.label;
        web.hidden = !message.url;
        web.href = message.url || "";
        web.textContent = message.virtual ? "Open Webmin in tab" : "Open Webmin";
        byId("network").textContent = message.network;
        byId("build").textContent = message.build;
        byId("share").disabled = !message.share;
        byId("restart").disabled = message.starting;
        byId("help").disabled = message.starting;
        if (message.starting) resetRim();
    }
};
socket.onclose = () => {
    sessions.enable(false);
    monitorEquipment(false);
    statusLine.textContent = "Emulator stopped";
    byId("help").disabled = true;
    usb.load({ stopped: true, error: "The emulator stopped. Download any drafts before closing." });
    web.hidden = true;
    byId("network").textContent = byId("room").hidden
        ? "Launch Media Puck to reconnect."
        : "Relaunch Virtual room to start a new session.";
    for (const id of ["share", "restart", "quit", "reset"]) byId(id).disabled = true;
    paint(new Uint8Array(466 * 466 * 2));
};
for (const type of ["share", "restart", "quit"]) byId(type).onclick = () => send({ type });
byId("reset").onclick = () => {
    if (window.confirm("Erase only this virtual puck, including its login, USB files and settings?"))
        send({ type: "reset" });
};
byId("clear").onclick = () => {
    lines.length = 0;
    log.textContent = "";
};
