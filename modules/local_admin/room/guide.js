/* global bindHealth, api, current, deviceStatus, display, el, pairingPending, presentGuide, report, show, withSetup, write */
/* exported bindGuide */
"use strict";

// Each step borrows the existing setup form, including validation, live
// observations and local approval. There is only one copy of every field.
function bindGuide() {
    const devices = {
        denon: {
            name: "Denon receiver",
            choice: "guideDenon",
            form: "receiverSetup",
            hint: "Find your receiver or enter its IP address and model. Verify the name on the receiver.",
        },
        tv: {
            name: "LG TV",
            choice: "guideTv",
            form: "tvSetup",
            hint: "Turn the TV on. Choose Find or enter its address. Approve the pairing prompt on the intended TV.",
        },
        shield: {
            name: "NVIDIA Shield",
            choice: "guideShield",
            form: "shieldSetup",
            hint: "Wake the Shield. Find it or enter its address, then enter the six characters on the TV.",
        },
        home_assistant: {
            name: "Home Assistant",
            choice: "guideAssistant",
            form: "haSetup",
            hint: "Find your server or enter its address. Review the selected switch and light assignments before saving.",
        },
    };
    const health = bindHealth(devices);
    const dialog = el("roomGuide"),
        next = el("guideNext");
    const keys = Object.keys(devices);
    let steps = [],
        index = 0,
        selected,
        revision,
        release,
        busy = false,
        checked,
        epoch = 0;

    function borrow(id, container, open) {
        const form = el(id);
        const marker = document.createComment("setup form");
        const expanded = form.open;
        form.before(marker);
        el(container).append(form);
        form.open = open;
        release = () => {
            form.open = expanded;
            marker.replaceWith(form);
            release = undefined;
        };
    }
    function forgetReport() {
        checked = undefined;
        el("guideReport").replaceChildren();
        write("guideResult", "");
    }
    function clear() {
        ++epoch;
        release?.();
        forgetReport();
        write("guideNotice", "");
        write("guideStatus", "");
        if (steps[index] === "home_assistant") el("token").value = "";
        if (steps[index] === "shield") el("shieldCode").value = "";
    }
    function nav() {
        const page = steps[index];
        const state = current.guide?.devices?.[page];
        write(
            "guideNext",
            page === "review"
                ? "Finish and lock"
                : devices[page] && state === "missing"
                  ? "Skip for now"
                  : "Continue",
        );
        show("guideBack", index > 0);
        for (const id of ["guideNext", "guideBack", "guideCheck", "guideRead", "guideClose"])
            el(id).disabled = busy;
    }
    function liveKey() {
        return JSON.stringify([
            current.guide?.revision,
            current.guide?.devices,
            current.watch.active,
            current.volumeLimit?.db,
            current.readings.tv?.on,
            current.readings.home_assistant,
        ]);
    }
    function refresh() {
        if (!dialog.open) return;
        const unlocked = current.pairing && current.guide?.selected;
        show("guideBody", Boolean(unlocked));
        show("guideNav", Boolean(unlocked));
        show("guideUnlock", !unlocked);
        if (!unlocked) {
            clear();
            steps = [];
            index = 0;
            selected = undefined;
            write("guideStep", "Room setup");
            write("guideTitle", "Setup is locked");
            write("guideHint", "Unlock to continue from the equipment saved on this puck.");
            return;
        }
        if (!steps.length) {
            open();
            return;
        }
        const page = steps[index];
        nav();
        if (devices[page]) {
            const state = current.guide.devices[page];
            const address = current.savedAddresses?.[page];
            write("guideStatus", deviceStatus(state) + (address ? "  " + address : ""));
        }
        if (page === "controls") {
            const limit = current.volumeLimit;
            write(
                "guideLimit",
                limit
                    ? limit.db === null
                        ? "Volume and mute stay off until you set a safe limit."
                        : "Volume and mute enabled up to " + limit.db + " dB."
                    : "",
            );
        }
        if (page === "review") {
            show("guideRead", Boolean(current.connected.denon && current.watch.active));
            if (checked && checked !== liveKey()) {
                forgetReport();
                write("guideResult", "Readings or settings changed. Check again for a current report.");
            }
        }
    }

    function update(data) {
        health(data);
        const mode = data.guide?.mode;
        write(
            "openGuide",
            mode === "start" ? "Start setup" : mode === "resume" ? "Continue setup" : "Room guide",
        );
        el("openGuide").classList.toggle("primary", mode === "start" || mode === "resume");
        show("guideWelcome", mode === "start" || mode === "resume");
        write(
            "guideWelcome",
            mode === "start"
                ? "New puck? Choose your equipment and check your first room."
                : mode === "resume"
                  ? "Your setup choices are saved on this puck."
                  : "",
        );
        refresh();
    }

    async function run(task) {
        if (busy) return;
        busy = true;
        nav();
        report("guideNotice", "");
        try {
            await task();
        } catch (error) {
            if (dialog.open) report("guideNotice", error.message, true);
        } finally {
            busy = false;
            nav();
        }
    }

    async function inspect(read) {
        const start = epoch;
        const value = current.guide.revision;
        forgetReport();
        write("guideResult", read ? "Reading receiver inputs..." : "Checking assignments...");
        try {
            const inputs = read ? await api("scene-inputs", {}) : undefined;
            if (start !== epoch || !dialog.open) return;
            const before = liveKey();
            const result = await api("guide", { action: "check", revision: value });
            if (start !== epoch || !dialog.open) return;
            if (value !== current.guide?.revision || result.revision !== value || before !== liveKey())
                throw Error("The room changed. Check again.");
            checked = before;
            presentGuide(devices, selected, result, inputs, current.volumeLimit);
        } catch (error) {
            if (start !== epoch) return;
            write("guideResult", "");
            throw error;
        }
    }
    function move(to) {
        clear();
        index = to;
        const page = steps[index],
            device = devices[page];
        write("guideStep", "Room setup  /  " + (index + 1) + " of " + steps.length);
        el("guideProgress").max = steps.length;
        el("guideProgress").value = index + 1;
        show("guideChoose", page === "choose");
        show("guideControls", page === "controls");
        show("guideReview", page === "review");
        if (device) {
            write("guideTitle", device.name);
            write("guideHint", device.hint);
            borrow(device.form, "guideForm", current.guide.devices[page] !== "reporting");
        } else if (page === "choose") {
            revision = current.guide.revision;
            write("guideTitle", "What do you use?");
            write(
                "guideHint",
                "Choose any devices to set up now. Skipping a device keeps its connection. Continue saves this list on the puck.",
            );
            for (const key of keys) el(devices[key].choice).checked = selected[key];
        } else if (page === "controls") {
            write("guideTitle", "Make it your room");
            write(
                "guideHint",
                "Review switch roles and source names. Keep the defaults or change them here. Every editor saves separately.",
            );
            borrow("volumeSetup", "guideVolume", false);
        } else {
            write("guideTitle", "Check your room");
            write(
                "guideHint",
                "Review current readings and required links. Read inputs to compare the receiver list. Try the physical routes later with the original remotes.",
            );
        }
        refresh();
        el("guideTitle").focus({ preventScroll: true });
        dialog.scrollTop = 0;
    }
    function blocked() {
        if (!current.pairing) return false;
        if (busy) return true;
        if (
            pairingPending(steps[index]) ||
            dialog.querySelector('button[type="submit"]:disabled:not([hidden])')
        ) {
            report("guideNotice", "Finish or cancel the current connection first.", true);
            return true;
        }
        return false;
    }
    function route() {
        steps = ["choose", ...keys.filter((k) => selected[k]), "controls", "review"];
    }
    async function advance() {
        const page = steps[index];
        if (page === "choose") {
            const choice = Object.fromEntries(keys.map((key) => [key, el(devices[key].choice).checked]));
            const data = await api("guide", { action: "plan", selected: choice, revision });
            if (!dialog.open || !current.pairing) return;
            display(data);
            selected = choice;
            route();
        }
        if (page === "review") {
            const data = await api("guide", { action: "finish", selected, revision: current.guide.revision });
            display(data);
            display(await api("allow-pairing", { allow: false }));
            dialog.close();
            return;
        }
        move(index + 1);
        if (steps[index] === "review") await inspect(false);
    }
    function open() {
        if (!current.guide?.selected) return;
        selected = { ...current.guide.selected };
        route();
        if (!dialog.open) dialog.showModal();
        let page = 0;
        if (current.guide.mode === "resume") {
            page = steps.findIndex(
                (key) => key === "controls" || (devices[key] && current.guide.devices[key] !== "reporting"),
            );
        }
        move(page);
    }
    const close = () => {
        if (!blocked()) dialog.close();
    };
    dialog.oncancel = (event) => {
        event.preventDefault();
        close();
    };
    dialog.onclose = clear;
    el("guideClose").onclick = close;
    for (const action of ["Room", "Scenes", "Display", "Pages"]) {
        el("guide" + action).onclick = () => el("edit" + action).click();
    }
    el("guideBack").onclick = () => {
        if (!blocked()) move(index - 1);
    };
    next.onclick = () => {
        if (!blocked()) void run(advance);
    };
    el("guideCheck").onclick = () => run(() => inspect(false));
    el("guideRead").onclick = () => run(() => inspect(true));
    el("guideUnlock").onclick = el("openGuide").onclick = () => withSetup(open);
    return { update };
}
