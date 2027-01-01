/* global el, write, withSetup */
/* exported presentGuide, deviceStatus, bindHealth */
"use strict";

function deviceStatus(state) {
    switch (state) {
        case "missing":
            return "No connection saved.";
        case "network":
            return "Saved address outside this network. Check Wi-Fi or enter a new address.";
        case "blocked":
            return "Saved HTTP access blocked on this network. Check Wi-Fi and the server address.";
        case "paused":
            return "Saved. Resume room updates to check the connection.";
        case "waiting":
            return "Saved. Waiting for the first reading.";
        case "stale":
            return "The last reading expired. Check the connection.";
        case "unavailable":
            return "Saved, but unavailable. Check the device and its access settings.";
        case "reporting":
            return "Receiving fresh readings.";
        default:
            return "Check the connection again.";
    }
}

// Show what the puck can confirm. A reachable receiver does not establish
// that a particular physical HDMI socket has a working source.
function presentGuide(devices, selected, report, inputs, limit) {
    const root = el("guideReport");
    root.replaceChildren();
    function group(title) {
        const heading = document.createElement("h4");
        heading.textContent = title;
        const list = document.createElement("ul");
        root.append(heading, list);
        return (name, description, style = "") => {
            const line = document.createElement("li"),
                label = document.createElement("strong");
            line.className = style;
            label.textContent = name;
            line.append(label, description);
            list.append(line);
        };
    }
    const chosen = Object.keys(devices).filter((key) => selected[key]);
    const equipment = group("Equipment");
    let fresh = 0;
    if (!chosen.length)
        equipment("No devices selected", "The guide skipped pairing. Saved connections stay in place.");
    for (const key of chosen) {
        const state = report.devices[key];
        if (state === "reporting") ++fresh;
        equipment(devices[key].name, deviceStatus(state), state === "reporting" ? "ready" : "issue");
    }
    if (limit)
        equipment(
            "Volume and mute",
            limit.db === null
                ? "Disabled. Choose a safe limit to enable them."
                : "Limit set to " + limit.db + " dB.",
        );
    if (report.switches.length) {
        const switches = group("Switch assignments");
        for (const role of report.switches) {
            const usage = [];
            if (role.required) usage.push("required for a scene");
            if (role.optional) usage.push("optional for a scene");
            if (role.guard) usage.push("checked before a power change");
            const state = role.state === "blocked" ? "check Home Assistant access" : role.state;
            const live = ["on", "off"].includes(role.state);
            switches(
                role.label,
                [state, ...usage].join(" / "),
                live ? "ready" : role.required || role.guard ? "issue" : "",
            );
        }
    }
    const scene = group("Scenes");
    let attention = 0;
    for (const item of report.scenes) {
        const issues = [],
            notes = [];
        if (item.receiver) issues.push("Check the receiver connection.");
        if (item.tv) issues.push("Check the TV connection.");
        if (item.tvPower) {
            issues.push(
                item.tvPower === "unknown"
                    ? "Check TV power."
                    : "Use the TV remote to turn it " + item.tvPower + " first.",
            );
        }
        const labels = (indices) =>
            indices.map((i) => report.switches[i]?.label || "unknown switch").join(", ");
        if (item.required.length)
            issues.push("Required switch needs attention. Check " + labels(item.required) + ".");
        if (item.optional.length)
            notes.push("Optional switch unavailable. Check " + labels(item.optional) + ".");
        if (item.tvInput) notes.push("Check " + item.tvInput + " on the TV.");
        if (item.input) {
            const row = inputs?.scenes[item.inputRow];
            const input = row?.reported;
            if (!inputs) notes.push("Receiver input " + item.input + " not checked.");
            else if (!row || row.label !== item.label) issues.push("Read the receiver list again.");
            else if (!input) issues.push(item.input + " is missing from the receiver list.");
            else {
                if (input.visible === false) issues.push(item.input + " is hidden on the receiver.");
                else if (input.visible == null) notes.push("Visibility unknown for " + item.input + ".");
                const port = input.hdmi_port;
                const connection = port === 0 ? "no HDMI assigned" : port ? "HDMI " + port : "";
                notes.push([item.input, input.label, connection].filter(Boolean).join(" / ") + ".");
            }
        }
        if (issues.length) ++attention;
        scene(
            item.label,
            [...issues, ...notes].join(" ") || "No missing assignments.",
            issues.length ? "issue" : "",
        );
    }
    const count = chosen.length
        ? fresh +
          " of " +
          chosen.length +
          " selected " +
          (chosen.length === 1 ? "device" : "devices") +
          " reporting. "
        : "";
    write(
        "guideResult",
        count +
            (attention
                ? attention + " scene" + (attention === 1 ? " needs" : "s need") + " attention."
                : "No missing scene links.") +
            (inputs ? " Receiver list checked." : "") +
            " No equipment commands sent.",
    );
}

// This view only consumes the ordinary dashboard response. Keep the same
// controls in place as reports change so keyboard focus survives a poll.
function bindHealth(devices) {
    const details = el("equipmentHealth");
    const rows = new Map();
    let sample,
        built = false;

    function draw() {
        const health = sample?.health;
        if (!details.open || !health) return;
        for (const [key, device] of Object.entries(devices)) {
            if (!built) {
                const line = document.createElement("li");
                const name = document.createElement("strong");
                const value = document.createElement("span");
                const info = document.createElement("div");
                const edit = document.createElement("button");
                name.textContent = device.name;
                info.append(name, value);
                edit.type = "button";
                edit.textContent = "Review";
                edit.setAttribute("aria-label", "Review " + device.name + " connection");
                edit.onclick = () =>
                    withSetup(() => {
                        const target = el(device.form);
                        target.open = true;
                        target.scrollIntoView({ block: "start" });
                        target.querySelector("summary").focus({ preventScroll: true });
                    });
                line.append(info, edit);
                el("healthDevices").append(line);
                rows.set(key, { line, value });
            }
            const { line, value } = rows.get(key);
            const state = health.devices[key];
            value.textContent = deviceStatus(state);
            line.className = state === "reporting" ? "ready" : state === "missing" ? "" : "issue";
        }
        built = true;
        const list = el("healthExtras");
        list.replaceChildren();
        function add(label, text, issue) {
            const item = document.createElement("li");
            const name = document.createElement("strong");
            name.textContent = label;
            if (issue) item.className = "issue";
            item.append(name, text);
            list.append(item);
        }
        if (health.devices.home_assistant !== "missing") {
            for (const sw of health.switches) {
                const state = sw.state === "blocked" ? "Check Home Assistant access" : sw.state;
                add(sw.label, state, ["unavailable", "blocked"].includes(sw.state));
            }
        }
        if (health.cast) {
            const text = {
                reporting: "Receiving playback details.",
                waiting: "Waiting for the player.",
                ended: "Observation stopped. Check the app and input before starting again.",
            };
            add(
                "Cast",
                text[health.cast] || "No current reading. Check the Shield connection.",
                health.cast === "unavailable",
            );
        }
        const heos = sample.denonRecording?.heos?.health;
        if (heos) {
            const text = {
                observing: "Watching for changes during this recording.",
                waiting: "Waiting for the player.",
                ended: "Comparison ended.",
            };
            add(
                "HEOS",
                text[heos] || "No player reading. Receiver controls are separate.",
                heos === "unavailable",
            );
        }
    }

    details.ontoggle = draw;
    return (data) => {
        sample = data;
        if (data.health) {
            const present = Object.values(data.health.devices).filter((s) => s !== "missing");
            const ready = present.filter((s) => s === "reporting").length;
            const issue = data.health.switches.some((s) => s.state === "unavailable");
            write(
                "healthBrief",
                !present.length
                    ? ""
                    : present.includes("paused")
                      ? "Updates paused"
                      : issue
                        ? "Check switches"
                        : ready + " of " + present.length + " reporting",
            );
        }
        draw();
    };
}
