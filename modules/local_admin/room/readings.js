/* global action, api, el, presentRecording, show, write */
/* exported presentReadings, setupInputs */

function setupInputs() {
    const panel = el("sceneInputs");

    function addRow(input, item, scene) {
        const row = el(scene ? "sceneRows" : "otherRows").insertRow();
        const heading = document.createElement("th");
        heading.scope = "row";
        heading.textContent = scene || input;
        row.append(heading);
        if (scene) row.insertCell().textContent = input || "None";
        const label = row.insertCell();
        if (!item) {
            label.textContent = input ? "Not listed" : "-";
            if (input) label.className = "issue";
            return;
        }
        label.textContent = item.label || "No label";
        if (item.hdmi_port !== undefined) {
            const port = document.createElement("small");
            port.textContent = item.hdmi_port === 0 ? "No HDMI assigned" : "HDMI " + item.hdmi_port;
            label.append(port);
        }
        const status = document.createElement("small");
        status.textContent =
            item.visible === undefined ? "Visibility unknown" : item.visible ? "Visible" : "Hidden";
        if (!item.visible) status.className = "issue";
        label.append(status);
    }

    panel.addEventListener("toggle", () => {
        if (!panel.open) {
            show("inputResults", false);
            write("inputStatus", "");
        }
    });
    action("readInputs", "inputStatus", "Reading main zone...", async () => {
        show("inputResults", false);
        const { scenes, other, checked } = await api("scene-inputs", {});
        if (!panel.open) return "";
        el("sceneRows").replaceChildren();
        el("otherRows").replaceChildren();
        for (const scene of scenes) addRow(scene.input, scene.reported, scene.label);
        for (const item of other) addRow(item.input || item.source, item);
        show("otherInputs", other.length > 0);
        write("otherCount", "Other inputs (" + other.length + ")");
        show("inputResults", true);
        return "Snapshot at " + new Date(checked * 1000).toLocaleTimeString();
    });
}

function showCast(data) {
    const { active, message } = data.cast;
    const ready = data.watch.active && data.connected.shield && data.dial?.castReady;
    show("castPanel", ready || active || message);
    show("watchCast", ready || active);
    write("watchCast", active ? "Stop watching Cast" : "Watch Cast");
    const sample = data.readings.cast;
    let text = message;
    if (!text && !active) text = "Read progress from an existing Cast session on this Shield.";
    else if (!text && !sample) text = "Waiting for a fresh Cast reading.";
    else if (!text && (sample.active_input === false || sample.hdmi_standby))
        text = "Cast reports HDMI inactive.";
    else if (!text && !sample.playback)
        text = "No Cast playback reported. Native apps may not share progress.";
    else if (!text) {
        const media = sample.playback;
        const state = { PLAYING: "Playing", PAUSED: "Paused", BUFFERING: "Buffering" }[media.state];
        text = ["Cast", state, media.stream_type === "LIVE" ? "Live" : "", media.codecs]
            .filter(Boolean)
            .join(" | ");
    }
    write("castState", text);
}

// Presentation only. The room server timestamps, expires and filters observations.
function presentReadings(data) {
    const { denon: d, tv: t, shield: a, home_assistant: h } = data.readings;
    showCast(data);
    const level = d?.muted ? "Muted" : Number.isFinite(d?.db) ? d.db + " dB" : "";
    const power = (item) => (item?.on === undefined ? "Unknown" : item.on ? "On" : "Standby");

    function row(id, key, state, details, active) {
        const item = data.readings[key];
        if (item?.stale) {
            state = "Expired";
            details = ["Waiting for a fresh reading."];
        } else if (item?.error) {
            state = "Unknown";
            details = [item.error];
            if (item.attempt === item.limit && item.limit)
                details.push("Stopped after " + item.limit + " attempts");
            else if (item.attempt && data.watch.active)
                details.push("Retry " + item.attempt + "/" + (item.limit - 1) + " next");
        }
        show(id + "Again", data.connected[key] && (item?.error || (item?.stale && data.watch.active)));
        write(id + "State", state);
        el(id + "State").classList.toggle("active", Boolean(active));
        write(id + "Detail", details.filter(Boolean).join(" | "));
        const at = data.checked[key];
        write(
            id + "Time",
            at ? (item?.error ? "Attempted " : "Read ") + new Date(at * 1000).toLocaleTimeString() : "",
        );
    }

    row(
        "receiver",
        "denon",
        d ? power(d) : "-",
        [d?.model, d?.input, level, !data.connected.denon ? "Waiting for pairing" : ""],
        d?.on,
    );
    row(
        "tv",
        "tv",
        t ? power(t) : data.connected.tv ? "Paired" : "-",
        [
            t?.model,
            t?.input_label || t?.app_title || t?.app_id,
            t?.input_id,
            t?.sound_output,
            !data.connected.tv ? "Waiting for pairing" : "",
        ],
        t?.on,
    );
    row(
        "shield",
        "shield",
        a ? power(a) : data.connected.shield ? "Paired" : "-",
        [a?.model, a?.app_id, !data.connected.shield ? "Waiting for pairing" : ""],
        a?.on,
    );
    const outlets = h && !h.error && !h.stale ? Object.entries(h) : [];
    row(
        "ha",
        "home_assistant",
        outlets.length ? "Linked" : "-",
        [
            ...outlets.map(([role, item]) => (item.label || role) + " | " + item.state),
            data.readings.home_assistant_notice || (!outlets.length && "Home Assistant"),
        ],
        outlets.length,
    );

    const panel = el("signal");
    const s = d?.signal;
    panel.replaceChildren();
    if (d?.on) {
        for (const [label, value] of [
            ["Input codec", s?.codec],
            ["Input channels", s?.channels?.join(", ")],
            ["Sample rate", s?.rate],
            ["Listening mode", d.sound],
            ["Compression", s?.compression],
            ["HDMI in", s?.hdmi_in],
            ["Range in", s?.hdr_in],
            ["HDMI out", s?.hdmi_out],
            ["Range out", s?.hdr_out],
            ["Dynamic Volume", s?.dynamic_volume],
            ["Dynamic EQ", s?.dynamic_eq],
            ["Loudness management", s?.loudness],
        ]) {
            if (value == null || value === "") continue;
            const field = document.createElement("div");
            const title = document.createElement("dt");
            const result = document.createElement("dd");
            title.textContent = label;
            result.textContent = typeof value === "boolean" ? (value ? "On" : "Off") : value;
            field.append(title, result);
            panel.append(field);
        }
    }
    panel.hidden = !panel.childElementCount;

    const watch = data.watch;
    const checkable = data.connected.denon && watch.active && !data.dialError;
    // Keep the original values visible if updates pause during a comparison.
    show("audioCheck", checkable || !el("audioResults").hidden);
    show("denonRecording", checkable || Boolean(data.denonRecording));
    presentRecording(data.denonRecording);
    show("sceneInputs", checkable);
    if (!checkable) el("sceneInputs").open = false;
    write("watch", watch.active ? "Pause updates" : "Resume updates");
    el("watch").setAttribute("aria-pressed", String(watch.active));
    const paired = Object.values(data.connected).some(Boolean);
    show("refresh", paired);
    show("watch", paired);
    write(
        "summary",
        watch.active
            ? "Connected devices update automatically."
            : watch.message || (paired ? "Updates paused." : "Connect a device to get started."),
    );
}
