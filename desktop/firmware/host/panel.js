/* global byId, bindDial, paint, usbEditor */
"use strict";
const socket = new WebSocket("ws://" + location.host + "/panel");
socket.binaryType = "arraybuffer";
const send = (message) => {
    if (socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
};
const usb = usbEditor(send);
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
    if (message.type === "usb") usb.load(message);
    if (message.type === "output") {
        lines.push(message.line);
        if (lines.length > 160) lines.shift();
        log.textContent = lines.join("\n");
        log.scrollTop = log.scrollHeight;
    }
    if (message.type === "status") {
        statusLine.textContent = message.label;
        web.hidden = !message.url;
        web.href = message.url || "";
        web.textContent = "Open Webmin";
        byId("network").textContent = message.network;
        byId("build").textContent = message.build;
        byId("share").disabled = !message.share;
        byId("restart").disabled = message.starting;
        byId("help").disabled = message.starting;
        if (message.starting) resetRim();
    }
};
socket.onclose = () => {
    statusLine.textContent = "Emulator stopped";
    byId("help").disabled = true;
    usb.load({ stopped: true, error: "The emulator stopped. Download any drafts before closing." });
    web.hidden = true;
    byId("network").textContent = "Launch Media Puck to reconnect.";
    for (const id of ["share", "restart", "quit"]) byId(id).disabled = true;
    paint(new Uint8Array(466 * 466 * 2));
};
for (const type of ["share", "restart", "quit"]) byId(type).onclick = () => send({ type });
byId("clear").onclick = () => {
    lines.length = 0;
    log.textContent = "";
};
