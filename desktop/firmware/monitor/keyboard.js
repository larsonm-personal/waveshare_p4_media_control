/* global byId, keyboardUsage */
/* exported bindKeyboard */

// Only the virtual peripheral lives here. The first byte is the Report Reference
// ID, followed by the characteristic value for the selected example Report Map.
function keyboardReport(layout, down) {
    const bitmap = layout === "bitmap";
    const bytes = new Uint8Array(bitmap ? 15 : 9);
    bytes[0] = bitmap ? 3 : 0;
    let slot = 3;
    for (const usage of down) {
        if (usage >= 224) bytes[1] |= 1 << (usage - 224);
        else if (bitmap) bytes[2 + (usage >> 3)] |= 1 << (usage & 7);
        else if (slot < bytes.length) bytes[slot++] = usage;
        else bytes.fill(1, 3); // Keyboard ErrorRollOver
    }
    return "kbd " + Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function bindKeyboard(writeLine) {
    const panel = byId("keyboard"),
        layout = byId("keyLayout"),
        link = byId("keyLink"),
        hold = byId("holdKeys"),
        output = byId("keyResult"),
        focus = byId("keyFocus"),
        tip = byId("keyTip");
    const hint = tip.textContent;
    const down = new Set();
    const caps = [...byId("keyCaps").querySelectorAll("button")];
    let connected = false;
    function report() {
        for (const cap of caps) cap.setAttribute("aria-pressed", String(down.has(Number(cap.dataset.usage))));
        if (connected) writeLine(keyboardReport(layout.value, down));
    }
    function release() {
        down.clear();
        report();
    }
    function connect(value) {
        connected = value;
        link.textContent = connected ? "Disconnect" : "Reconnect";
        byId("keyRepeat").disabled = !connected;
        writeLine(connected ? "kbd " + layout.value : "kbd drop");
        // On reconnect a held combination must stay held until the user releases it.
        report();
    }
    link.onclick = () => connect(!connected);
    layout.onchange = () => connect(true);
    byId("keyClear").onclick = release;
    byId("keyRepeat").onclick = report;
    for (const cap of caps) {
        const usage = Number(cap.dataset.usage);
        cap.onclick = () => {
            if (!down.delete(usage)) down.add(usage);
            report();
            if (usage < 224 && !hold.checked && down.delete(usage)) report();
        };
    }

    // PC key events are opt-in and scoped to one focused button. Tab leaves it.
    function listen(enabled) {
        focus.setAttribute("aria-pressed", String(enabled));
        tip.textContent = enabled
            ? "Try the keys above. Tab or click away to stop. Browsers may reserve some combinations."
            : hint;
        release();
    }
    focus.onclick = () => {
        focus.focus();
        listen(focus.getAttribute("aria-pressed") !== "true");
    };
    focus.onblur = () => listen(false);
    window.addEventListener("blur", () => {
        if (document.activeElement === focus) listen(false);
    });
    // Include the other modifier keys even though they have no on-screen cap.
    const otherModifiers = new Map([
        ["ShiftRight", 229],
        ["AltRight", 230],
        ["MetaLeft", 227],
        ["MetaRight", 231],
    ]);
    function physical(event) {
        if (focus.getAttribute("aria-pressed") !== "true") return;
        event.stopPropagation();
        const cap = caps.find((button) => button.dataset.code === event.code);
        const usage = cap
            ? Number(cap.dataset.usage)
            : (otherModifiers.get(event.code) ?? keyboardUsage(event.code));
        if (usage === undefined) return;
        if (!event.metaKey) event.preventDefault();
        if (event.repeat) return; // The puck clocks held arrows.
        if (event.type === "keydown") down.add(usage);
        else down.delete(usage);
        report();
    }
    focus.onkeydown = physical;
    focus.onkeyup = physical;

    return {
        line(text) {
            const [, count, mods, usage] = text.split(" ");
            const cap = caps.find((button) => button.dataset.usage === usage);
            if (cap) output.textContent = "#" + count + "   " + mods + " + " + cap.textContent;
            else if (usage) output.textContent = "#" + count + "   " + mods + " + key " + usage;
            else if (count === "ready") output.textContent = "Ready for a shortcut";
            else if (count === "disconnected") output.textContent = "Disconnected";
            else output.textContent = "Report map rejected";
        },
        enable(ready) {
            if (ready && panel.disabled) connect(true);
            panel.disabled = !ready;
        },
        reset() {
            connected = false;
            panel.disabled = true;
            layout.value = "array";
            hold.checked = false;
            listen(false);
            output.textContent = "Waiting for the puck";
        },
    };
}
