/* global paintPanel */
"use strict";

const byId = (id) => document.getElementById(id);
const { events, panels } = JSON.parse(byId("recording").textContent);
const cursor = byId("cursor");
const context = document.querySelector("canvas").getContext("2d");
const pixels = context.createImageData(466, 466);
const notes = new Map();
cursor.max = events.length - 1;

function clock(ms) {
    if (ms == null) return "-";
    const seconds = Math.floor(ms / 1000);
    return Math.floor(seconds / 60) + ":" + String(seconds % 60).padStart(2, "0");
}

function showHeos(index) {
    const { heos, denon } = events[index];
    byId("heos").hidden = !heos;
    if (!heos) return;
    const input = denon.input || (denon.on === false ? "Standby" : "Unknown");
    const end = events[index + 1] ? "next reading" : "end of recording";
    byId("interval").textContent = "Denon " + input + " | From this reading to the " + end;
    const rows = byId("changes");
    rows.replaceChildren();
    const issues = {
        NO_MATCH: "No unique player at the receiver address",
        UNAVAILABLE: "HEOS unavailable",
        LIMIT: "HEOS recording limit reached",
    };
    function message(row, text, span) {
        const cell = row.insertCell();
        cell.colSpan = span;
        cell.textContent = text;
    }
    if (!heos.length) message(rows.insertRow(), "No HEOS changes in this interval.", 5);
    for (const item of heos) {
        const row = rows.insertRow();
        row.insertCell().textContent = (item.at_ms / 1000).toFixed(2) + "s";
        if (issues[item.state]) {
            message(row, issues[item.state], 4);
            continue;
        }
        const state = item.state[0] + item.state.slice(1).toLowerCase();
        const duration = item.duration_ms ? " / " + clock(item.duration_ms) : "";
        for (const value of [
            state,
            item.source_id,
            item.media_revision,
            clock(item.position_ms) + duration,
        ]) {
            row.insertCell().textContent = value ?? "-";
        }
    }
}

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
    showHeos(index);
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
