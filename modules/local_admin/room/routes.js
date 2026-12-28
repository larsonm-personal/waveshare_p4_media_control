/* global el, saveFile, show, write */
/* exported setupRoutes */

"use strict";

const routeDevices = {
    tv: {
        title: "LG TV",
        fields: { input_id: "Input", app_id: "App", sound_output: "Sound out", model: "Model" },
    },
    denon: { title: "Denon", fields: { input: "Input" } },
    shield: { title: "Shield", fields: { app_id: "App" } },
};

// Copy only the facts shown in the comparison. Never retain the room profile,
// custom HDMI labels, app titles or raw connection errors in a saved report.
function routeSnapshot({ connected, readings, checked, watch }) {
    const result = {};
    for (const [key, device] of Object.entries(routeDevices)) {
        if (!connected[key]) continue;
        const item = readings[key];
        const row = { checked: checked[key] };
        result[key] = row;
        if (!watch.active) row.issue = "Paused";
        else if (!item) row.issue = "Waiting";
        else if (item.error) row.issue = "Unavailable";
        else if (item.stale || readings.expired_inputs?.[key]) row.issue = "Expired";
        else {
            row.on = item.on;
            for (const field of Object.keys(device.fields)) {
                if (item[field] && (item.on === true || field === "model")) row[field] = item[field];
            }
        }
    }
    return result;
}

function setupRoutes() {
    const panel = el("routeCheck");
    const table = el("routeRows");
    const mark = el("routeMark");
    let before;
    let latest;

    function addRow(label) {
        const row = table.insertRow();
        const heading = document.createElement("th");
        heading.scope = "row";
        heading.textContent = label;
        row.append(heading);
        return row;
    }

    function draw() {
        table.replaceChildren();
        show("routeSave", Boolean(before));
        show("routeReset", Boolean(before));
        mark.hidden = Boolean(before);
        if (!panel.open || !latest) return;
        mark.disabled = latest.tv.on === undefined;
        let hint = "Mark the inputs before switching sources with the original remotes.";
        if (before) hint = "Switch one input with its remote. Wait for the reading times to update.";
        if (mark.disabled)
            hint =
                latest.tv.issue === "Paused" ? "Room updates are paused." : "Waiting for a fresh TV reading.";
        write("routeHint", hint);
        for (const [key, now] of Object.entries(latest)) {
            const start = before?.[key];
            const device = routeDevices[key];
            const heading = addRow(device.title);
            heading.className = "device";
            for (const item of [start, now]) {
                const cell = heading.insertCell();
                cell.textContent = item?.checked ? new Date(item.checked * 1000).toLocaleTimeString() : "-";
            }
            for (const [field, label] of Object.entries({ on: "Power", ...device.fields })) {
                const row = addRow(label);
                for (const item of [start, now]) {
                    const cell = row.insertCell();
                    const value = item?.[field];
                    if (value === undefined) {
                        cell.textContent = item ? (field === "on" && item.issue) || "Unknown" : "-";
                        cell.className = "missing";
                    } else {
                        cell.textContent = field === "on" ? (value ? "On" : "Standby") : value;
                        if (start?.[field] !== undefined && value !== start[field])
                            cell.className = "different";
                    }
                }
            }
        }
    }

    mark.onclick = () => {
        before = latest;
        draw();
    };
    el("routeReset").onclick = () => {
        before = undefined;
        draw();
    };
    el("routeSave").onclick = () => {
        saveFile(
            "room-routes.local.json",
            JSON.stringify({ before, latest }, null, 2) + "\n",
            "application/json",
        );
    };
    panel.ontoggle = () => {
        if (!panel.open) before = undefined;
        draw();
    };
    return (data) => {
        show("routeCheck", data.connected.tv);
        if (!data.connected.tv) {
            panel.open = false;
            before = latest = undefined;
            return;
        }
        latest = routeSnapshot(data);
        if (before && Object.keys(before).some((key) => !latest[key])) before = undefined;
        if (panel.open) draw();
    };
}
