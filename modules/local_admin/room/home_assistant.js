/* global action, current, el, report, show, value, write */
/* exported bindHomeAssistant, showSavedLinks */

"use strict";

// Compare the installed bindings with ordinary room readings. Never use
// discovery results, unsaved picker values or the last Check states reply.
let lastChannels;
function showSavedLinks(data) {
    const saved = data.pairing && data.profile?.ha?.switches;
    const health = data.health?.devices.home_assistant;
    const readings = data.readings?.home_assistant;
    const timing = data.profile?.ha?.timing;
    const channels = Object.entries(saved || {}).map(([role, id]) => {
        const state = readings?.[role]?.state;
        let status = "Unavailable";
        if (!data.watch.active || health === "paused") status = "Paused";
        else if (health === "stale" || readings?.stale) status = "Expired";
        else if (health === "waiting") status = "Waiting";
        else if (health === "reporting" && (state === "on" || state === "off"))
            status = timing?.[role] ? state : "Expired";
        return { role, label: data.roles[role], id, status };
    });
    // Updating a timer must not interrupt selection of a long channel ID.
    const key = JSON.stringify(channels);
    const list = el("savedChannels");
    if (lastChannels !== key) {
        lastChannels = key;
        list.replaceChildren();
        for (const { role, label, id, status } of channels) {
            const row = document.createElement("li");
            const badge = document.createElement("strong");
            badge.textContent = status;
            badge.classList.toggle("warning", status !== "on" && status !== "off");
            const entity = document.createElement("code");
            entity.textContent = id;
            row.append(badge, label && label !== role ? label + " | " + role : role, entity);
            if (status === "on" || status === "off") {
                const time = document.createElement("small");
                time.className = "checked";
                row.append(time);
            }
            list.append(row);
        }
        show("savedLinks", channels.length > 0);
    }
    channels.forEach(({ role }, index) => {
        const time = list.children[index].querySelector("small");
        if (!time) return;
        const { age_ms, read_ms } = timing[role];
        time.textContent = "Reply age " + (age_ms / 1000).toFixed(1) + " s | Read took " + read_ms + " ms";
    });
}

// The shared pairing flow owns cancellation, address confirmation and timeouts.
// Only this form handles the token and maps equipment roles to HA entity IDs.
function bindHomeAssistant(request, cancel) {
    // Each channel appears in multiple role pickers. Keep one reading per entity.
    const readings = new Map();

    function clearChoices() {
        readings.clear();
        cancel();
        show("assign", false);
        el("switches").replaceChildren();
        report("haResult", "");
    }

    function chooseServer(origin, source) {
        el("origin").value = origin;
        el("token").value = "";
        el("allowHttp").checked = false;
        clearChoices();
        report("haSearch", origin && source ? source + " | " + origin : "");
        const http = origin.startsWith("http://");
        show("httpWarning", http);
        el("allowHttp").required = http;
        write(
            "warningText",
            "Allow unencrypted access to " +
                origin +
                ". This sends the token in plain text. A device using the same address on this Wi-Fi and subnet could receive it. Prefer HTTPS.",
        );
        const saved = current?.savedAddresses?.home_assistant;
        const reuse = saved && origin.replace(/\/$/, "") === saved;
        el("token").required = !reuse;
        el("token").placeholder = reuse ? "Leave blank to use the saved token" : "Long-lived access token";

        const link = el("securityLink");
        link.hidden = true;
        link.removeAttribute("href");
        if (/^https?:\/\/[a-zA-Z0-9][a-zA-Z0-9.-]*(?::[0-9]{1,5})?\/?$/.test(origin)) {
            try {
                const server = new URL(origin);
                link.target = "_blank";
                link.rel = "noopener noreferrer";
                link.href = server.origin + "/profile/security";
                link.hidden = false;
            } catch {
                /* Incomplete port or address. */
            }
        }
    }

    // Native selectors can truncate the channel suffix on narrow screens.
    function showSelectedLinks() {
        for (const row of el("switches").children) {
            const picker = row.querySelector("select");
            const id = picker.value === "keep" ? "" : picker.value;
            row.querySelector("code").textContent = id;
            const state = id ? readings.get(id) || "Unchecked" : "";
            const badge = row.querySelector(".link-state");
            badge.textContent = state;
            badge.classList.toggle(
                "warning",
                state === "unavailable" || state === "unknown" || state === "Unchecked",
            );
        }
    }

    function showChoices({ choices, assigned, accessories, lighting = {} }) {
        const names = Object.keys(choices).sort((a, b) => choices[a].label.localeCompare(choices[b].label));
        el("switches").replaceChildren();
        readings.clear();
        for (const id of names) readings.set(id, choices[id].state);
        for (const [role, label] of Object.entries({ ...current.roles, ...lighting })) {
            const scene = Object.hasOwn(lighting, role);
            const available = scene ? ["ready"] : ["on", "off"];
            const row = document.createElement("label");
            row.dataset.role = role;
            const title = document.createElement("span");
            const state = document.createElement("span");
            state.className = "link-state";
            title.append(state, (scene ? "Lighting scene | " : "") + label + " | " + role);
            const picker = document.createElement("select");
            picker.name = scene ? "scene:" + role : role;
            picker.add(new Option("Unlinked", ""));
            for (const id of names) {
                if (scene !== id.startsWith("scene.")) continue;
                if (id.startsWith("light.") && !accessories.includes(role)) continue;
                const item = choices[id];
                const option = new Option(item.label === id ? id : item.label + " | " + id, id);
                option.disabled = id !== assigned[role] && !available.includes(item.state);
                picker.add(option);
            }
            if (assigned[role] && !choices[assigned[role]])
                picker.add(
                    new Option(
                        assigned[role] === "keep"
                            ? "Keep unavailable"
                            : "Keep unavailable | " + assigned[role],
                        assigned[role],
                    ),
                );
            picker.value = assigned[role] || "";
            row.append(title, picker, document.createElement("code"));
            el("switches").append(row);
        }
        showSelectedLinks();
        write(
            "switchHelp",
            Object.keys(lighting).length
                ? "Choose only lighting scenes you have reviewed in Home Assistant. Each tap runs all the scene's actions. Saving only reads states."
                : "Match each ID to its channel in Home Assistant. Choose Check states to refresh the readings without saving or switching anything.",
        );
        show("assign", true);
        el("assign").scrollIntoView({ block: "nearest" });
    }

    async function submitLinks(preview) {
        const switches = {},
            lighting_scenes = {};
        for (const [role, id] of new FormData(el("assign"))) {
            if (role.startsWith("scene:")) lighting_scenes[role.slice(6)] = id;
            else switches[role] = id;
        }
        if (preview && !Object.values({ ...switches, ...lighting_scenes }).some(Boolean))
            return "Choose a device to check first.";
        const origin = value("origin");
        el("linkFields").disabled = true;
        readings.clear();
        showSelectedLinks();
        try {
            const result = await request(preview ? "check-links" : "assign", {
                origin,
                switches,
                lighting_scenes,
            });
            if (!result) return undefined;
            if (preview) {
                for (const [role, state] of Object.entries(result.states)) {
                    const id = switches[role] || lighting_scenes[role];
                    if (id && id !== "keep") readings.set(id, state);
                }
                showSelectedLinks();
                return "Checked at " + new Date().toLocaleTimeString() + ". No changes saved.";
            }
            chooseServer(origin.replace(/\/$/, ""), "Saved server");
            return "Home Assistant connected. The assignments are saved in home_assistant.jsonc.";
        } finally {
            el("linkFields").disabled = false;
        }
    }

    el("origin").oninput = () => chooseServer(value("origin"), "");
    el("token").oninput = clearChoices;
    el("allowHttp").onchange = clearChoices;
    action("ha", "haResult", "Checking the token and finding devices...", async () => {
        const form = {
            origin: value("origin"),
            token: el("token").value,
            allow_http: el("allowHttp").checked,
        };
        el("token").value = "";
        const result = await request("switches", form);
        if (!result) return undefined;
        showChoices(result);
        return "Choose a different device for each role or leave it unlinked.";
    });
    el("switches").onchange = () => {
        showSelectedLinks();
        report("haResult", "");
    };
    action("checkLinks", "haResult", "Reading selected devices...", () => submitLinks(true));
    action("assign", "haResult", "Checking selected devices...", () => submitLinks(false));
    return chooseServer;
}
