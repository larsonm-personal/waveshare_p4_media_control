/* global paintPanel */
"use strict";

const byId = (id) => document.getElementById(id);
const { events, panels } = JSON.parse(byId("recording").textContent);
const cursor = byId("cursor");
const context = document.querySelector("canvas").getContext("2d");
const pixels = context.createImageData(466, 466);
const notes = new Map();
cursor.max = events.length - 1;

async function select(index) {
    const { at_ms: at, read_ms: duration, denon } = events[index];
    cursor.value = index;
    byId("previous").disabled = index === 0;
    byId("next").disabled = index === events.length - 1;
    byId("count").textContent = "Reading " + (index + 1) + " of " + events.length;
    cursor.setAttribute("aria-valuetext", byId("count").textContent);
    byId("elapsed").textContent = (at / 1000).toFixed(3) + " s / " + duration + " ms read";
    byId("power").textContent = denon.stale
        ? "Expired"
        : denon.error
          ? "Unavailable"
          : denon.on
            ? "On"
            : "Standby";
    const signal = denon.signal || {};
    const facts = byId("facts");
    facts.replaceChildren();
    for (const [label, value] of [
        ["Source ID", denon.input],
        ["Level", denon.db === undefined ? "" : denon.db.toFixed(1) + " dB"],
        ["Mute", denon.muted === undefined ? "" : denon.muted ? "On" : "Off"],
        ["Input codec", signal.codec],
        ["Input channels", signal.channels?.join(", ")],
        ["Sample rate", signal.rate],
        ["Listening mode", denon.sound],
        ["Compression", signal.compression],
        ["Puck restriction", denon.compression_limit],
        ["Loudness management", signal.loudness],
        ["Dynamic EQ", signal.dynamic_eq],
        ["Dynamic Volume", signal.dynamic_volume],
        ["HDMI in", signal.hdmi_in],
        ["Range in", signal.hdr_in],
        ["HDMI out", signal.hdmi_out],
        ["Range out", signal.hdr_out],
    ]) {
        const title = document.createElement("dt");
        title.textContent = label;
        const detail = document.createElement("dd");
        detail.textContent = typeof value === "boolean" ? (value ? "On" : "Off") : value || "-";
        facts.append(title, detail);
    }
    byId("note").value = notes.get(index) || "";
    const raw = Uint8Array.from(atob(panels[index]), (c) => c.charCodeAt(0));
    const stream = new Blob([raw]).stream().pipeThrough(new DecompressionStream("deflate"));
    const bytes = new Uint8Array(await new Response(stream).arrayBuffer());
    if (cursor.valueAsNumber === index) paintPanel(context, pixels, bytes);
}

byId("previous").onclick = () => select(cursor.valueAsNumber - 1);
byId("next").onclick = () => select(cursor.valueAsNumber + 1);
cursor.oninput = () => select(cursor.valueAsNumber);
byId("note").oninput = (event) => {
    const value = event.target.value.trim();
    if (value) notes.set(cursor.valueAsNumber, value);
    else notes.delete(cursor.valueAsNumber);
    byId("save").disabled = notes.size === 0;
};
byId("save").onclick = () => {
    const marked = [];
    for (const [index, event] of events.entries()) {
        if (notes.has(index)) marked.push({ reading: index + 1, ...event, note: notes.get(index) });
    }
    const link = document.createElement("a");
    link.download = "denon-notes.local.json";
    link.href = URL.createObjectURL(
        new Blob([JSON.stringify(marked, null, 2)], { type: "application/json" }),
    );
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
};
select(0);
