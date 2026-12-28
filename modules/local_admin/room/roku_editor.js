/* global el, show, write, keypadEdits */
/* exported setupRokuEditor */
"use strict";

// The keypad shares the IR picker with image remotes. It has no artwork or IP actions.
function setupRokuEditor(infrared) {
    const mode = el("rokuMode");
    const pad = el("rokuKeys");
    const names = {
        back: "Back",
        up: "Up",
        home: "Home",
        left: "Left",
        select: "OK",
        right: "Right",
        down: "Down",
    };
    let route, edits, key;
    for (const [id, name] of Object.entries(names)) {
        const button = document.createElement("button");
        button.type = "button";
        button.dataset.key = id;
        button.append(name, document.createElement("span"));
        button.onclick = () => select(id);
        pad.append(button);
    }

    function load(value) {
        route = value ? structuredClone(value) : { destination: "", device: "roku", commands: {} };
        edits = keypadEdits(route, value);
        key = Object.keys(route.commands)[0] ?? "up";
        mode.value = value ? "ir_only" : "off";
        update();
    }

    function showCommand() {
        infrared.select(key, !route.destination || !route.device, "Choose a puck and device");
    }

    function update() {
        if (edits.switchDevice()) showCommand();
        for (const button of pad.children) {
            const id = button.dataset.key;
            const command = route.commands[id];
            button.setAttribute("aria-pressed", String(key === id));
            button.lastElementChild.textContent = command || "Not set";
            button.title = command || "";
        }
        show("undoRokuKey", edits.changed(key));
        write("rokuSelection", "Editing " + names[key]);
    }

    function select(id) {
        key = id;
        showCommand();
        update();
    }
    el("undoRokuKey").onclick = () => {
        edits.undo(key);
        select(key);
    };

    function open() {
        const enabled = mode.value === "ir_only";
        show("remoteRouting", enabled);
        show("remoteMap", enabled);
        write(
            "rokuHint",
            enabled
                ? "Assign tested keys only. Empty keys stay off."
                : "Choose IR only to map Roku keys. Saving with Off removes the assignments.",
        );
        infrared.edit(enabled ? route : null);
        if (enabled) select(key);
    }
    mode.onchange = open;
    return { load, open, update, selection: () => (mode.value === "ir_only" ? route : null) };
}
