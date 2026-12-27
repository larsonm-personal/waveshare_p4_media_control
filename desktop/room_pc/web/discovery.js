/* global deviceChoice, withSetup */
/* exported devicePicker */

"use strict";

// Both views use the same search results. Only a deliberate selection can change a form.
function devicePicker(load, select) {
    const scan = document.getElementById("scan");
    const nearby = document.getElementById("nearby");
    const groups = new Map();
    const types = {
        denon: ["Denon", "No receiver replied. Check its network settings or enter its IP and model."],
        tv: ["LG TV", "No TV replied. Turn on the LG and check its IP address in Network settings."],
        shield: ["Shield / Android TV", "No Android TV replied. Check the Shield's network settings."],
        home_assistant: ["Home Assistant", "No server replied. Check its address and port."],
    };

    function button(label, click) {
        const node = document.createElement("button");
        node.type = "button";
        node.textContent = label;
        node.onclick = click;
        return node;
    }

    function choice(item) {
        const name = item.name || item.model || types[item.device][0];
        return deviceChoice({ ...item, name }, () => select(item.device, item));
    }

    function render(kind) {
        const group = groups.get(kind);
        const { find, card, overview, devices, pending, error } = group;
        find.disabled = Boolean(pending);
        scan.disabled = Array.from(groups.values()).some((entry) => entry.pending);
        for (const root of [card, overview]) {
            root.replaceChildren();
            if (pending || error || !devices.length) {
                const note = document.createElement("p");
                note.textContent = pending ? "Searching..." : error || types[kind][1];
                if (error) note.className = "error";
                root.append(note);
            }
            if (pending) continue;
            for (const item of devices) root.append(choice(item));
            if (!devices.length && root === overview) {
                const actions = document.createElement("div");
                actions.className = "controls";
                actions.append(
                    button("Retry", () => search(kind)),
                    button("Enter address", () => select(kind)),
                );
                root.append(actions);
            }
        }
    }

    async function search(device) {
        const kinds = device === "all" ? [...groups.keys()] : [device];
        const pending = load(device);
        for (const kind of kinds) {
            groups.get(kind).pending = pending;
            render(kind);
        }
        const { devices, failed, error } = await pending.catch((failure) => ({
            devices: [],
            failed: kinds,
            error: failure.message,
        }));
        for (const kind of kinds) {
            const group = groups.get(kind);
            if (group.pending !== pending) continue; // Setup ended or another scan replaced it.
            group.pending = null;
            group.error = failed.includes(kind) ? error || "Search failed. Check Wi-Fi and retry." : "";
            group.devices = devices.filter((item) => item.device === kind);
            render(kind);
        }
    }

    for (const [kind, [title]] of Object.entries(types)) {
        const find = document.querySelector('[data-find="' + kind + '"]');
        const card = document.getElementById(find.getAttribute("aria-controls"));
        const section = document.createElement("section");
        const heading = document.createElement("h4");
        heading.textContent = title;
        const overview = document.createElement("div");
        overview.className = "discovered";
        section.append(heading, overview);
        document.getElementById("scanChoices").append(section);
        groups.set(kind, { find, card, overview, devices: [] });
        find.onclick = () => search(kind);
    }
    scan.onclick = () =>
        withSetup(() => {
            nearby.hidden = false;
            search("all");
            nearby.scrollIntoView({ block: "nearest" });
        });
    document.getElementById("hideScan").onclick = () => {
        nearby.hidden = true;
    };

    return {
        hasResults(kind) {
            const group = groups.get(kind);
            return group.card.hasChildNodes();
        },
        saved(kind, address) {
            const group = groups.get(kind);
            if (!group.devices.length) return;
            for (const item of group.devices) item.saved = (item.origin || item.host) === address;
            render(kind);
        },
        reset() {
            nearby.hidden = true;
            scan.disabled = false;
            for (const group of groups.values()) {
                group.pending = null;
                group.find.disabled = false;
                group.devices = [];
                group.card.replaceChildren();
                group.overview.replaceChildren();
            }
        },
    };
}
