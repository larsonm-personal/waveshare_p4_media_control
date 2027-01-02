/* global byId */
/* exported roomPanel */
"use strict";

// Keep the actual equipment and last authenticated Webmin report separate.
// A command changes neither display until its owner publishes a reading.
function roomPanel(send) {
    const phone = byId("handset");
    const reload = byId("reloadPhone");
    const origin = "https://127.0.0.1:18445";
    const fronts = byId("fronts");
    let active = false,
        observed,
        received = 0,
        timer;
    const rows = new Map();
    const fields = byId("wireFields");
    fields.onchange = ({ target }) => {
        if (!active) return;
        const value = target.type === "checkbox" ? target.checked : target.value;
        send({ type: "equipment", action: "wire", key: target.name, value });
    };
    function drawPath(id, parts) {
        const line = byId(id);
        const key = parts.join(" / ");
        if (line.dataset.path === key) return;
        line.dataset.path = key;
        line.replaceChildren();
        if (!parts.length) add(line, "li", "No signal", "empty");
        for (const part of parts) add(line, "li", part, "");
    }
    function drawWiring({ config, video, audio, picture, history, pending }) {
        fields.disabled = !active;
        for (const field of fields.elements) {
            if (field.type === "checkbox") field.checked = config[field.name];
            else if (field.value !== config[field.name]) field.value = config[field.name];
        }
        const direct = config.layout === "direct";
        byId("portMap").textContent = direct
            ? "HDMI 1 receives Shield. HDMI 2 receives Disc and Cable through Denon."
            : "HDMI 1 receives Disc and Player through Denon. HDMI 2 receives Roku directly.";
        byId("linkToShield").textContent = (direct ? "TV" : "Receiver") + " controls Shield";
        byId("shieldToLink").textContent = "Shield controls " + (direct ? "TV" : "receiver");
        const badge = byId("picture");
        const text = picture + (pending ? " / " + pending + " pending" : "");
        if (badge.textContent !== text) badge.textContent = text;
        badge.classList.toggle("warning", picture !== "Picture");
        drawPath("videoPath", video);
        drawPath("audioPath", audio);
        const changes = byId("signalChanges");
        if (!byId("wireOptions").open) return;
        const key = JSON.stringify(history.at(-1) ?? null);
        if (changes.dataset.last === key) return;
        changes.dataset.last = key;
        changes.replaceChildren();
        for (const { ms, id, source, target, value } of history.slice().reverse()) {
            const row = add(changes, "li", "", source);
            add(row, "span", ms + "  #" + id, "");
            add(row, "span", source, "");
            add(row, "span", target + " " + value, "");
        }
        if (!history.length) add(changes, "li", "No changes yet", "empty");
    }

    const specs = [
        [
            "denon",
            "Denon",
            [
                ["power", "Power"],
                ["softer", "-0.5 dB"],
                ["louder", "+0.5 dB"],
                ["mute", "Mute"],
                ["disc", "Disc"],
                ["player", "Player"],
                ["cable", "Cable"],
                ["phone", "Phone"],
                ["returnAudio", "TV audio"],
                ["audio", "Format"],
            ],
        ],
        [
            "tv",
            "LG TV",
            [
                ["power", "Power"],
                ["hdmi1", "HDMI 1"],
                ["hdmi2", "HDMI 2"],
                ["home", "Home"],
            ],
        ],
        [
            "shield",
            "Shield",
            [
                ["power", "Power"],
                ["app", "Switch app"],
            ],
        ],
        [
            "cast",
            "Cast",
            [
                ["back", "-10 s"],
                ["play", "Play"],
                ["pause", "Pause"],
            ],
        ],
        [
            "heos",
            "HEOS",
            [
                ["back", "Restart"],
                ["play", "Play"],
                ["pause", "Pause"],
            ],
        ],
        [
            "assistant",
            "Home Assistant",
            [
                ["switch.rack_a", "Rack A"],
                ["switch.rack_b", "Rack B"],
                ["switch.sofa_a", "Sofa A"],
                ["switch.sofa_b", "Sofa B"],
            ],
        ],
    ];
    function add(parent, tag, text, style) {
        const item = document.createElement(tag);
        item.textContent = text;
        item.className = style;
        parent.append(item);
        return item;
    }
    for (const [id, title, buttons] of specs) {
        const section = add(fronts, "section", "", "front");
        section.setAttribute("aria-label", title + " remote");
        const line = add(section, "div", "", "frontLine");
        add(line, "h3", title, "");
        const actual = add(line, "span", "Waiting", "actual");
        const reported = add(section, "p", "Puck / No reading", "reported");
        const keys = add(section, "div", "", "keys");
        const controls = new Map();
        for (const [key, label] of buttons) {
            const button = add(keys, "button", label, "");
            button.type = "button";
            button.disabled = true;
            button.onclick = () => {
                if (active) send({ type: "equipment", action: "press", device: id, key });
            };
            controls.set(key, button);
        }
        rows.set(id, { actual, reported, controls });
    }
    const trial = byId("trialFields");
    const device = byId("faultDevice");
    const effect = byId("faultMode");
    const when = byId("faultDelay");
    const apply = byId("applyFault");
    const wifi = byId("networkCut");
    let latest;
    for (const [id, label] of specs) device.add(new Option(label, id));
    function showFaults() {
        for (const option of effect.options) {
            const key = option.value;
            option.hidden =
                key.startsWith("switch.") || key === "unstick"
                    ? device.value !== "assistant"
                    : (key === "lose" || key === "disarm") && !["denon", "assistant"].includes(device.value);
            option.disabled = option.hidden;
        }
        if (effect.selectedOptions[0]?.hidden) effect.value = "normal";
        when.disabled = !["slow", "silent", "disconnect", "offline", "reboot", "normal"].includes(
            effect.value,
        );
        if (when.disabled) when.value = "0";
        if (!latest) return;
        const state = latest.faults[device.value];
        byId("faultState").textContent = [
            state.mode,
            state.moved ? "moved to " + state.address : state.address,
            "replacements " + state.replacements,
            state.lose && "reply loss armed",
            state.stuck && state.stuck + " stuck",
        ]
            .filter(Boolean)
            .join(" / ");
    }
    device.onchange = effect.onchange = showFaults;
    function change(action, key, device, delay) {
        if (!active) return;
        byId("faultHint").textContent = "";
        send({ type: "equipment", action, key, device, delay });
    }
    apply.onclick = () => change("fault", effect.value, device.value, Number(when.value));
    wifi.onclick = () => change("fault", latest.wifi ? "leave" : "join", "network");
    for (const key of byId("timeActions").children)
        key.onclick = () => change(key.value === "mark" ? "mark" : "clock", key.value);
    function drawTrial(snapshot, accepted) {
        latest = snapshot;
        trial.disabled = !active;
        const { mode, ms, next, seed, history, warning, omitted, paused } = snapshot.timeline;
        byId("trialTime").textContent =
            (mode === "normal" ? "Running" : mode === "step" ? "Stepping" : paused ? "Paused" : "Pausing") +
            " / " +
            ms +
            " ms";
        byId("nextEvent").textContent = next
            ? "Next at " + next.at + " ms / " + next.label
            : paused
              ? "Step one second or schedule an effect."
              : "Pause to step one second or schedule an effect.";
        for (const button of byId("timeActions").children)
            button.disabled =
                button.value === "mark"
                    ? !paused || Boolean(next)
                    : button.value === mode ||
                      (button.value === "pause" && mode === "paused") ||
                      (button.value === "step" && !next);
        wifi.textContent = snapshot.wifi ? "Drop Wi-Fi" : "Restore Wi-Fi";
        if (warning || accepted === false)
            byId("faultHint").textContent =
                warning || "Cannot apply. Check the next event or queue capacity.";
        showFaults();
        if (!byId("interruptions").open) return;
        const log = byId("trialHistory");
        const text = [
            "Seed " + seed + (omitted ? " / " + omitted + " earlier omitted" : ""),
            ...history
                .slice()
                .reverse()
                .map((row) => [row.ms, row.device, row.action, row.value].join(" ").trim()),
        ].join("\n");
        if (text !== log.textContent) log.textContent = text;
    }
    // Native keyboard activation stays on the focused control. Do not also
    // send a simulated centre tap or wheel step to the dial.
    for (const node of [byId("equipment"), byId("phone"), byId("room")]) {
        node.addEventListener("keydown", (e) => {
            if (e.key === " " || e.key.startsWith("Arrow") || e.key === "Enter") {
                if (e.repeat && e.target.tagName === "BUTTON") e.preventDefault();
                e.stopPropagation();
            }
        });
        node.addEventListener("wheel", (e) => e.stopPropagation());
    }
    const power = (on) => (on === undefined ? "Power unknown" : on ? "On" : "Standby");
    function clock(ms) {
        if (!Number.isFinite(ms)) return "--:--";
        const s = Math.floor(ms / 1000);
        return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
    }
    function describe(id, value) {
        if (id === "denon")
            return [
                power(value.on),
                value.input ?? "No source",
                Number.isFinite(value.db) ? value.db + " dB" : "No level",
                value.muted === undefined ? "Mute unknown" : value.muted ? "Muted" : "Unmuted",
                value.codec || "No format",
            ].join(" / ");
        if (id === "tv" || id === "shield") return power(value.on) + " / " + (value.app || "No app");
        if (id === "assistant")
            return value.roles.map((r) => r.label + " " + r.state).join(" / ") || "No links";
        return (value.state ?? "Unknown") + " / " + clock(value.ms);
    }
    function renderReports() {
        const expired = observed && (!observed.watching || performance.now() - received > 8000);
        byId("verify").hidden = Boolean(observed);
        byId("rackHelp").textContent = observed
            ? "Green shows each device. The puck updates when it reads the change."
            : "Use the equipment remotes here. Sign in on the phone to compare puck readings.";
        byId("freshness").textContent = !observed
            ? "No readings"
            : expired
              ? "Stale readings"
              : "Webmin connected";
        for (const [id, row] of rows) {
            const value = observed?.[id];
            const missing = !value || value.status === "missing";
            const stale = !missing && (expired || value.status === "stale");
            row.reported.textContent =
                "Puck / " + (missing ? "No reading" : (stale ? "Stale / " : "") + describe(id, value));
            row.reported.classList.toggle("expired", Boolean(stale));
        }
    }
    function resetReports() {
        observed = undefined;
        renderReports();
    }
    // A navigation (including Webmin sign-out) ends the old display session.
    phone.addEventListener("load", resetReports);
    window.addEventListener("message", (event) => {
        if (
            !active ||
            phone.hidden ||
            event.source !== phone.contentWindow ||
            event.origin !== origin ||
            event.data?.type !== "puck-reading"
        )
            return;
        if (event.data.reading) {
            observed = event.data.reading;
            received = performance.now();
        } else received = -Infinity;
        renderReports();
    });
    reload.onclick = () => {
        resetReports();
        phone.hidden = false;
        phone.src = origin + "/";
        reload.textContent = "Reload";
        byId("verify").textContent = "If blocked, verify the certificate in a tab, then reload here.";
    };
    return {
        connect(online) {
            active = online;
            reload.disabled = !online;
            fields.disabled = trial.disabled = true;
            clearInterval(timer);
            if (online) timer = setInterval(renderReports, 1000);
            else {
                resetReports();
                phone.hidden = true;
                phone.removeAttribute("src");
                reload.textContent = "Load phone";
                for (const { actual, controls } of rows.values()) {
                    actual.textContent = "Waiting";
                    for (const button of controls.values()) button.disabled = true;
                }
            }
        },
        update(snapshot, accepted) {
            drawTrial(snapshot, accepted);
            drawWiring(snapshot.wiring);
            const { denon, tv, shield, cast, heos, assistant, events, online } = snapshot;
            const actual = {
                denon: describe("denon", { ...denon, muted: denon.mute }),
                tv: describe("tv", { on: tv.power === "Active", app: tv.appId }),
                shield: describe("shield", shield),
                cast: describe("cast", { state: cast.state, ms: cast.position * 1000 }),
                heos: describe("heos", { state: heos.state, ms: heos.position }),
                assistant: "Two plugs / four channels",
            };
            for (const [id, row] of rows) {
                const fault = snapshot.faults[id];
                const status = !online[id]
                    ? "Offline"
                    : fault.mode !== "normal"
                      ? fault.mode
                      : fault.lose
                        ? "Reply loss armed"
                        : fault.stuck
                          ? "Outlet stuck"
                          : "";
                row.actual.textContent = (status ? status + " / " : "") + actual[id];
                for (const [key, button] of row.controls) {
                    button.disabled = !active;
                    if (id === "assistant") {
                        button.setAttribute("aria-pressed", String(assistant[key] === "on"));
                        button.textContent = button.textContent.split(" / ")[0] + " / " + assistant[key];
                    }
                }
            }
            byId("observations").textContent = events
                .slice(-8)
                .map(
                    (event) =>
                        event.sequence + "  " + event.source + " / " + event.name + " / " + event.action,
                )
                .join("\n");
        },
    };
}
