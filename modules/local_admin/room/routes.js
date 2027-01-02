/* global api, el, saveFile, show, write */
/* exported setupRoutes */

"use strict";

const routeDevices = {
    tv: {
        title: "LG TV",
        fields: { input_id: "Input", app_id: "App", sound_output: "Sound out", model: "Model" },
    },
    denon: { title: "Denon", fields: { input: "Input" } },
    shield: {
        title: "Shield",
        fields: {
            app_id: "App",
            active_input: "Cast HDMI active",
            hdmi_standby: "Cast HDMI standby",
            captions_listed: "Cast subtitles listed",
            captions_selected: "Cast subtitles selected",
        },
    },
};

// Copy only the facts shown in the comparison. Never retain the room profile,
// custom HDMI labels, app titles or raw connection errors in a saved report.
function routeSnapshot({ connected, readings, checked, watch, cast }) {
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
            if (key === "tv" && item.on && item.input_unresolved) row.input_unresolved = true;
            for (const field of Object.keys(device.fields)) {
                if (key === "shield" && field !== "app_id") continue;
                if (field === "input_id" && row.input_unresolved) continue;
                if (item[field] && (item.on === true || field === "model")) row[field] = item[field];
            }
        }
    }
    const hdmi = readings.cast;
    if (result.shield && watch.active && cast?.active && hdmi && !hdmi.error && !hdmi.stale) {
        for (const key of ["active_input", "hdmi_standby"])
            if (typeof hdmi[key] === "boolean") result.shield[key] = hdmi[key];
        const tracks = hdmi.playback?.captions;
        if (result.shield.on === true && hdmi.active_input !== false && !hdmi.hdmi_standby && tracks) {
            if (Number.isInteger(tracks.listed)) result.shield.captions_listed = tracks.listed;
            if (Number.isInteger(tracks.selected)) result.shield.captions_selected = tracks.selected;
        }
    }
    return result;
}

function setupRoutes() {
    const panel = el("routeCheck");
    const table = el("routeRows");
    const mark = el("routeMark");
    const plan = el("routePlan");
    const network = el("routeNetwork");
    const method = el("routeMethod");
    const buttons = el("routeButtons");
    let before;
    let latest;
    let tvGap;
    let trial;
    let message = "";

    function clearShield() {
        for (const field of [network, method, buttons]) field.value = "unknown";
    }
    plan.onchange = () => {
        clearShield();
        draw();
    };

    function discard(id) {
        // A lost connection cannot leave the trace running indefinitely.
        if (id !== undefined) void api("route-recording", { action: "discard", id }).catch(() => {});
    }

    function reset() {
        discard(trial?.status?.id);
        clearShield();
        before = tvGap = trial = undefined;
        message = "";
    }

    function readingTime(item) {
        return item?.checked ? new Date(item.checked * 1000).toLocaleTimeString() : "-";
    }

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
        const status = trial?.status;
        const wake = plan.value === "shield-wake";
        const shield = wake || plan.value === "shield-sleep";
        show("routeShield", shield);
        show("routeMethodLabel", wake);
        show("routeButtonsLabel", wake);
        for (const field of [plan, network, method, buttons]) field.disabled = Boolean(trial);
        mark.disabled = latest.tv.on === undefined || Boolean(trial);
        show("routeMarks", Boolean(status?.recording));
        const captions = trial?.plan === "captions";
        show("routeVisible", captions);
        show("routeAbsent", captions);
        for (const id of ["routeDark", "routeStable", "routeVisible", "routeAbsent", "routeSave"])
            el(id).disabled = Boolean(trial?.busy);
        let progress = "";
        if (status) {
            const period = status.recording
                ? status.seconds + " s left."
                : status.limited
                  ? "Limit reached. Saved changes stop here."
                  : "Recording complete. Save now.";
            progress =
                "Recorded " + status.changes + (status.changes === 1 ? " event. " : " events. ") + period;
        }
        write("routeProgress", [message, progress].filter(Boolean).join(" "));
        let hint = "Mark the inputs before switching sources with the original remotes.";
        if (shield) hint = "Mark the start before the Shield test. Leave any unknown settings as Unknown.";
        if (before) hint = "Try the planned action. Mark what you see on the physical display.";
        if (captions && before)
            hint = "Use the original remote during dialogue. Mark what you see, even if Cast disagrees.";
        if (latest.tv.on === undefined)
            hint =
                latest.tv.issue === "Paused" ? "Room updates are paused." : "Waiting for a fresh TV reading.";
        // Prefer the puck's trace. Standby and reconnect may both fit
        // between dashboard polls. Keep the phone's observation separate.
        if (trial?.gap) {
            const { issue, at_ms, previous_on } = trial.gap;
            hint = "The puck recorded the first TV interruption (" + issue + ") at " + at_ms / 1000 + " s. ";
            hint +=
                typeof previous_on === "boolean"
                    ? "The TV last reported " +
                      (previous_on ? "On" : "Standby") +
                      " before the interruption. "
                    : "The preceding TV power state was unknown. ";
            hint += "A missing reading cannot confirm power off.";
        } else if (tvGap) {
            const last = tvGap.previous;
            hint = "First TV interruption seen by Webmin (" + tvGap.issue + "). ";
            if (last) {
                hint += "Last reported power was " + (last.on ? "On" : "Standby");
                if (last.checked) hint += " at " + readingTime(last);
                hint += ". ";
            }
            hint += "A missing reading cannot confirm power off.";
        }
        write("routeHint", hint);
        for (const [key, now] of Object.entries(latest)) {
            const start = before?.[key];
            const device = routeDevices[key];
            const heading = addRow(device.title);
            heading.className = "device";
            for (const item of [start, now]) {
                const cell = heading.insertCell();
                cell.textContent = readingTime(item);
            }
            for (const [field, label] of Object.entries({ on: "Power", ...device.fields })) {
                if (
                    field.startsWith("captions_") &&
                    !captions &&
                    now[field] === undefined &&
                    start?.[field] === undefined
                )
                    continue;
                const row = addRow(label);
                for (const item of [start, now]) {
                    const cell = row.insertCell();
                    const value = item?.[field];
                    if (field === "input_id" && item?.input_unresolved) {
                        cell.textContent = "Unconfirmed";
                        cell.className = "missing";
                    } else if (value === undefined) {
                        cell.textContent = item ? (field === "on" && item.issue) || "Unknown" : "-";
                        cell.className = "missing";
                    } else {
                        cell.textContent =
                            field === "on"
                                ? value
                                    ? "On"
                                    : "Standby"
                                : typeof value === "boolean"
                                  ? value
                                      ? "Yes"
                                      : "No"
                                  : value;
                        if (start?.[field] !== undefined && value !== start[field])
                            cell.className = "different";
                    }
                }
            }
        }
    }

    mark.onclick = async () => {
        if (trial || !panel.open || mark.disabled) return;
        const started = latest;
        const active = { plan: plan.value, busy: true };
        // Keep the operator's choices separate from the device timeline.
        if (active.plan === "shield-sleep") active.shieldTrial = { network: network.value };
        if (active.plan === "shield-wake") {
            active.shieldTrial = {
                network: network.value,
                method: method.value,
                simplifiedWakeButtons: buttons.value,
            };
        }
        trial = active;
        message = "Starting comparison...";
        draw();
        try {
            const status = await api("route-recording", { action: "start" });
            if (trial !== active) {
                discard(status.id);
                return;
            }
            before = started;
            active.status = status;
            active.gap = status.tv_gap;
            active.busy = false;
            message = "";
        } catch (error) {
            if (trial !== active) return;
            trial = undefined;
            message = error.message;
        }
        draw();
    };
    el("routeReset").onclick = () => {
        reset();
        draw();
    };
    async function record(action) {
        const active = trial;
        if (!active?.status || active.busy) return;
        active.busy = true;
        message = "";
        draw();
        try {
            const result = await api("route-recording", { action, id: active.status.id });
            if (trial !== active) return;
            active.gap ??= result.tv_gap;
            if (action === "download") {
                const report = {
                    plan: active.plan,
                    shieldTrial: active.shieldTrial,
                    before,
                    latest,
                    tvGap,
                    timeline: result,
                };
                saveFile(
                    "room-routes.local.json",
                    JSON.stringify(report, null, 2) + "\n",
                    "application/json",
                );
            } else {
                active.status = result;
                message = {
                    dark: "Dark screen noted.",
                    stable: "Stable picture noted.",
                    captions_visible: "Recorded visible subtitles.",
                    no_captions_visible: "Recorded no visible subtitles.",
                }[action];
            }
        } catch (error) {
            if (trial === active) message = error.message;
        } finally {
            active.busy = false;
            if (trial === active) draw();
        }
    }
    el("routeDark").onclick = () => record("dark");
    el("routeStable").onclick = () => record("stable");
    el("routeVisible").onclick = () => record("captions_visible");
    el("routeAbsent").onclick = () => record("no_captions_visible");
    el("routeSave").onclick = () => record("download");
    panel.ontoggle = () => {
        if (!panel.open) reset();
        draw();
    };
    return (data) => {
        show("routeCheck", data.connected.tv);
        if (!data.connected.tv) {
            panel.open = false;
            reset();
            latest = undefined;
            return;
        }
        if (trial?.status) {
            const next = data.routeRecording;
            if (next?.id === trial.status.id) {
                trial.missing = false;
                trial.gap ??= next.tv_gap;
                if (next.changes >= trial.status.changes && next.seconds <= trial.status.seconds)
                    trial.status = next;
            } else if (trial.missing || !data.watch.active) {
                clearShield();
                before = tvGap = trial = undefined;
                message = "Comparison ended. Mark a new start.";
            } else {
                // One state request may already have been in flight at start.
                trial.missing = true;
            }
        }
        const previous = latest?.tv;
        latest = routeSnapshot(data);
        if (before && Object.keys(before).some((key) => !latest[key])) reset();
        // Freeze the first gap across retries and reconnects. Never reach back
        // across a pause or an unknown reading to infer the previous power.
        const issue = latest.tv.issue;
        if (before && !tvGap && (issue === "Unavailable" || issue === "Expired")) {
            tvGap = { issue };
            if (typeof previous?.on === "boolean")
                tvGap.previous = { on: previous.on, checked: previous.checked };
        }
        if (panel.open) draw();
    };
}
