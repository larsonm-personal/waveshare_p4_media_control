/* global api, current, denonLevel, el, report, show, write */
/* exported bindPreview */
"use strict";

// This view owns only a read. Running a scene still needs a current,
// visible dial target and goes through normal gesture admission.
function bindPreview() {
    const dialog = el("scenePreview");
    const picker = el("previewTarget");
    const rows = el("previewSteps");
    let job, revision, version, pairing, picture, previous, wiring;
    const check = bindWiring(dialog, close);

    function result(card, index) {
        const part = document.createElement("section");
        if (index || card.comparison?.state === "changed") {
            const heading = document.createElement("h4");
            heading.textContent = card.label + " | " + card.reason;
            part.append(heading);
        }
        function note(text, attention = false) {
            const paragraph = document.createElement("p");
            paragraph.textContent = text;
            if (attention) paragraph.className = "attention";
            part.append(paragraph);
        }
        if (card.shieldAtFinish) {
            const state = { on: "awake", off: "asleep", unknown: "no power report" };
            note("Shield at completion | " + state[card.shieldAtFinish]);
        }
        if (card.step) note("Last step | " + card.step);
        if (card.unconfirmed)
            note(card.unconfirmed + " may still take effect. Check the device before retrying.", true);
        function list(label, items, count) {
            if (!count) return;
            const remaining = count - items.length;
            note(label + " | " + items.join(", ") + (remaining ? " and " + remaining + " more" : ""));
        }
        list("Matched at last check", card.matched, card.matchedCount);
        list("Skipped", card.skipped, card.skippedCount);
        if (card.comparison) note(card.comparison.detail, card.comparison.state === "changed");
        if (card.state !== "confirmed") note(card.next);
        return part;
    }
    function results() {
        const cards = current.sceneResults || [];
        const key = JSON.stringify(cards, (name, value) => (name === "ageSeconds" ? undefined : value));
        if (key === previous) return;
        previous = key;
        show("sceneResults", Boolean(cards.length));
        const latest = cards[0];
        if (latest) {
            const summary = latest.comparison?.state === "changed" ? "Changed since scene" : latest.reason;
            write("sceneResultHeading", latest.label + " | " + summary);
        }
        el("sceneResultCards").replaceChildren(...cards.map(result));
    }

    function clear(message) {
        job?.abort();
        job = undefined;
        picture = undefined;
        show("wiring", false);
        report("previewStatus", message);
        write("previewRules", "");
        rows.replaceChildren();
    }
    function close() {
        if (dialog.open) dialog.close();
        clear("");
        check.reset();
        picker.replaceChildren();
    }

    function line(item, conditional) {
        const row = document.createElement("li");
        const heading = document.createElement("div");
        heading.className = "previewTitle";
        const name = document.createElement("b");
        name.textContent = item.name;
        const badge = document.createElement("span");
        badge.textContent = (item.optional ? "Optional | " : "") + item.need;
        if (["Link needed", "Unavailable", "Wait", "Check"].includes(item.need))
            badge.className = "attention";
        heading.append(name, badge);
        row.append(heading);
        const details = document.createElement("p");
        const stage = {
            before: "Before routing",
            "power guard": conditional ? "Only if power changes" : "Power guard",
            route: "Route",
            after_route: "After routing",
            audio: "Sound",
        }[item.stage];
        const values =
            item.need === "Matches"
                ? item.target
                : "Now " + item.seen + " | " + (item.need === "If" ? "Test " : "Target ") + item.target;
        details.textContent = [stage, item.group, values].filter(Boolean).join(" | ");
        row.append(details);
        const notes = [];
        if (item.note && item.note !== "optional") notes.push(item.note);
        if (item.settleMs && item.need !== "Matches")
            notes.push("Receiver must be on for " + item.settleMs + " ms first.");
        if (item.need === "If") notes.push("The puck checks the codec again after routing.");
        if (notes.length) {
            const more = document.createElement("p");
            more.textContent = notes.join(" ");
            row.append(more);
        }
        return row;
    }

    function paint(plan) {
        if (wiring) {
            report("previewStatus", "");
            check.paint(plan);
            show("wiring", true);
            return;
        }
        const next = JSON.stringify(plan);
        if (next === picture) return;
        picture = next;
        report("previewStatus", plan.title + " | " + plan.detail);
        const notes = [];
        if (plan.replaces) notes.push("Starting would replace the running scene.");
        if (plan.linked) notes.push("TV power can affect the receiver. Check again after a change.");
        if (plan.quietMs)
            notes.push("Keep protected outlets off for " + plan.quietMs + " ms before changing power.");
        write("previewRules", notes.join(" "));
        rows.replaceChildren(...plan.steps.map((item) => line(item, plan.conditionalGuard)));
    }

    async function read() {
        if (!dialog.open || document.hidden || job) return;
        const target = current.scenes.find((item) => item.id === picker.value);
        if (!target) return;
        const active = new AbortController();
        job = active;
        try {
            const plan = await api("scene-preview/" + target.slot, undefined, active.signal);
            if (job !== active || !dialog.open || document.hidden) return;
            if (plan.revision !== revision || plan.id !== picker.value || plan.slot !== target.slot) {
                close();
                return;
            }
            if (plan.version !== current.dial.version) {
                clear("Room changed. Checking again...");
                return;
            }
            paint(plan);
        } catch (error) {
            if (job !== active) return;
            clear("");
            report("previewStatus", error.message, true);
        } finally {
            if (job === active) job = undefined;
        }
    }

    function update(full) {
        if (full) results();
        if (!dialog.open) return;
        if (revision !== current.sceneRevision || pairing !== current.pairing || !current.dial) {
            close();
            return;
        }
        // Wiring uses only the installed targets. Refresh observations
        // from the dashboard without polling the preview or input list.
        if (wiring && check.refresh()) return;
        if (version !== current.dial.version) {
            version = current.dial.version;
            clear("Checking current readings...");
        } else if (!full) return;
        void read();
    }
    function open(checkRoute) {
        wiring = checkRoute;
        check.reset();
        write("previewHeading", wiring ? "Check wiring" : "Scene preview");
        show("previewHint", !wiring);
        if (!current?.scenes?.length || !current.dial) return;
        picker.replaceChildren(
            ...current.scenes.map((target) => {
                const choice = document.createElement("option");
                choice.textContent = target.label;
                choice.value = target.id;
                return choice;
            }),
        );
        const slot = current.dial.scene?.slot ?? (current.scenes.length > 1 ? 1 : 0);
        picker.value = (current.scenes[slot] ?? current.scenes[0]).id;
        revision = current.sceneRevision;
        pairing = current.pairing;
        version = current.dial.version;
        clear("Checking current readings...");
        dialog.showModal();
        dialog.scrollTop = 0;
        void read();
    }
    el("openPreview").onclick = () => open(false);
    el("openWiring").onclick = () => open(true);
    picker.onchange = () => {
        check.reset();
        clear("Checking current readings...");
        void read();
    };
    el("closePreview").onclick = close;
    dialog.onclose = () => {
        if (!dialog.open) close();
    };
    return { update, close };
}

// This view is local to a single scene selection. Only the explicit
// main-zone list check can start an equipment read.
function bindWiring(dialog, close) {
    const button = el("wiringRead");
    let request, plan;
    function reset() {
        request?.abort();
        request = plan = undefined;
        button.disabled = true;
        write("wiringAssignment", "");
        write("wiringService", "");
        for (const id of ["wiringTarget", "wiringLive", "wiringOutlets"]) el(id).replaceChildren();
        el("wiringObservation").value = "";
    }

    function list(id, items) {
        const rows = items.map((text) => {
            const row = document.createElement("li");
            row.textContent = text;
            return row;
        });
        el(id).replaceChildren(...rows);
    }

    function paint(next) {
        plan = next;
        const r = plan.route;
        const { health, readings, watch, connected, dial } = current;
        const players = { disc: "Blu-ray", shield: "Shield", roku: "Roku", phone: "Phone", none: "None" };
        list("wiringTarget", [
            "Receiver / " + r.receiver + " / " + (r.input || "No source target"),
            "TV / " + r.tv + " / " + (r.tvInput || "No input target"),
            "Player / " + players[r.player],
        ]);
        function reading(key, label, fields) {
            const item = readings[key];
            const state = health.devices[key];
            let value;
            if (!watch.active) value = "Updates paused";
            else if (item?.stale || readings.expired_inputs?.[key] || state === "stale") value = "Expired";
            else if (state !== "reporting" || !item || item.error)
                value = state === "reporting" ? "Unavailable" : state;
            else if (item.on === false) value = "Standby";
            else if (item.on !== true) value = "Power unknown";
            else value = ["On", ...fields(item)].filter(Boolean).join(" / ");
            return label + " / " + value;
        }
        const live = [
            reading("denon", "Main zone", (d) => [
                d.input || "Source unknown",
                Number.isFinite(d.db) ? denonLevel(d.db) : "Level unknown",
                typeof d.muted === "boolean" ? (d.muted ? "Muted" : "Unmuted") : "Mute unknown",
                d.model,
            ]),
            reading("tv", "TV", (t) => [
                t.input_unresolved ? "Input unconfirmed" : t.input_id || (!t.app_id && "Input unknown"),
                !t.input_unresolved && t.input_label,
                t.app_id && "App " + t.app_id,
                t.sound_output ? "Sound out " + t.sound_output : "Sound output unknown",
                t.model,
            ]),
            reading("shield", "Shield", (s) => [s.app_id ? "App " + s.app_id : "App unknown", s.model]),
        ];
        if (watch.active && dial.nowPlaying?.player) live.push("Dial player / " + dial.nowPlaying.player);
        list("wiringLive", live);
        list(
            "wiringOutlets",
            health.switches.map((role, slot) => {
                const goals = r.switches
                    .filter((task) => task.slot === slot)
                    .map(
                        (task) =>
                            (task.on ? "on" : "off") +
                            " " +
                            task.stage +
                            (task.required ? "" : " (optional)"),
                    );
                const state = watch.active ? role.state : "paused";
                return (
                    "Role " +
                    (slot + 1) +
                    " / " +
                    role.label +
                    " / Target " +
                    (goals.join(", ") || "none") +
                    " / Now " +
                    state
                );
            }),
        );
        write(
            "wiringService",
            health.switches.length
                ? "Home Assistant / " + health.devices.home_assistant
                : "No switch roles configured.",
        );
        const available = watch.active && connected.denon && Boolean(r.input);
        button.disabled = !available || Boolean(request);
        show("wiringCompare", connected.tv);
        if (!available) {
            request?.abort();
            request = undefined;
            write(
                "wiringAssignment",
                r.input
                    ? "Resume updates or check the receiver connection to read assignments."
                    : "No receiver input requested.",
            );
        } else if (!el("wiringAssignment").textContent) write("wiringAssignment", "Assignment not checked.");
    }

    button.onclick = async () => {
        if (button.disabled || !plan) return;
        const job = new AbortController();
        request = job;
        button.disabled = true;
        write("wiringAssignment", "Reading main zone...");
        try {
            const data = await api("scene-inputs", {}, job.signal);
            if (job.signal.aborted || !dialog.open || document.hidden) return;
            // The receiver list omits the synthetic All off slot.
            const row = data.scenes[plan.slot - 1];
            if (!row || row.label !== plan.label || row.input !== plan.route.input) throw Error();
            const item = row.reported;
            const port = item?.hdmi_port;
            const details = item
                ? [
                      item.source,
                      item.label,
                      port == null ? "Assignment unknown" : port === 0 ? "No HDMI assigned" : "HDMI " + port,
                      item.visible == null ? "Visibility unknown" : item.visible ? "Visible" : "Hidden",
                  ]
                      .filter(Boolean)
                      .join(" / ")
                : "Source missing from main-zone list";
            write(
                "wiringAssignment",
                (data.checked
                    ? "Snapshot " + new Date(data.checked * 1000).toLocaleTimeString()
                    : "Snapshot. Puck time unavailable") +
                    " / " +
                    details,
            );
        } catch {
            if (!job.signal.aborted)
                write("wiringAssignment", "Could not verify the main-zone list. Read again.");
        } finally {
            if (request === job) {
                request = undefined;
                button.disabled = false;
            }
        }
    };
    el("wiringCompare").onclick = () => {
        close();
        const panel = el("routeCheck");
        panel.open = true;
        panel.querySelector("summary").focus();
        panel.scrollIntoView({ block: "start" });
    };
    function refresh() {
        if (!plan) return false;
        paint(plan);
        return true;
    }
    return { paint, reset, refresh };
}
