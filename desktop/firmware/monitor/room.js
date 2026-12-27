/* global byId */
/* exported bindRoom */

// Keep the same field order as roomReadings(). A switch name comes from
// the boot inventory. Values only change on a new firmware observation.
function bindReadings() {
    const list = byId("readings");
    const fields = [];
    function add(label) {
        const row = document.createElement("div");
        const title = document.createElement("dt"),
            value = document.createElement("dd");
        title.textContent = label;
        row.append(title, value);
        list.append(row);
        fields.push(value);
    }
    return {
        add,
        update(values) {
            fields.forEach((field, i) => {
                const value = values[i] || "-";
                if (value === field.textContent) return;
                field.textContent = value;
                field.dataset.uncertain = String(value === "Unknown" || value === "Stale");
            });
            list.hidden = false;
        },
        reset() {
            list.hidden = true;
            list.replaceChildren();
            fields.length = 0;
            for (const label of ["Denon", "LG TV", "Player", "Receiver audio"]) add(label);
        },
    };
}

// The firmware reports the available switches at boot and sends ROOM
// after a command or state change. Keep the pending selection local.
function bindRoom(write) {
    const panel = byId("room"),
        outlet = byId("outlet"),
        response = byId("response");
    const link = byId("link"),
        connection = byId("connection"),
        drop = byId("dropLevel");
    const test = byId("switchTest"),
        fault = byId("fault");
    const tvLink = byId("tvLink");
    const readings = bindReadings();
    const draft = byId("draft"),
        download = byId("downloadDraft");
    function clearDraft() {
        if (download.href) URL.revokeObjectURL(download.href);
        download.removeAttribute("href");
        draft.hidden = true;
    }
    // The dial supplies the complete scene. Download only on a separate click.
    function offerDraft(json) {
        clearDraft();
        draft.hidden = false;
        const label = byId("draftLabel");
        try {
            const scene = JSON.parse(json);
            const file = new Blob([JSON.stringify(scene, null, 2), "\n"], { type: "application/json" });
            download.download = "scene-draft.local.json";
            download.href = URL.createObjectURL(file);
            download.hidden = false;
            label.textContent = scene.label;
        } catch {
            download.hidden = true;
            label.textContent = "Incomplete export. Edit the draft and save again.";
        }
    }
    let reported = false;
    function send(line) {
        panel.disabled = true;
        reported = false;
        write(line);
    }
    connection.onclick = () => send("n");
    byId("remoteInput").onclick = () => send("i");
    byId("handheld").onclick = () => send("h");
    drop.onclick = () => send("l");
    tvLink.onchange = () => send("cec " + tvLink.value);
    test.onclick = () => {
        fault.hidden = !fault.hidden;
        test.setAttribute("aria-expanded", String(!fault.hidden));
    };
    byId("applyFault").onclick = () => send("s " + outlet.value + " " + response.value);
    return {
        get guide() {
            if (tvLink.value === "standby")
                return "The simulated TV can put the Denon in standby. Turning the TV back on won't wake the receiver.";
            if (tvLink.value === "both")
                return 'The simulated Denon follows the TV on and off. Watch for "via HDMI-CEC" in the Equipment log.';
            return "";
        },
        line(text) {
            if (text.startsWith("DRAFT ")) {
                offerDraft(text.slice(6));
                return true;
            }
            if (text.startsWith("READINGS\t")) {
                readings.update(text.split("\t").slice(1));
                return false;
            }
            const item = /^SWITCH (\d+) ([01]) (.+)$/.exec(text);
            if (item) {
                outlet.add(new Option(item[3], item[1], false, item[2] === "1"));
                readings.add(item[3]);
            }
            if (!text.startsWith("ROOM ")) return false;
            const [, connected, power, input, armed, slot, mode, cec, editable] = text.split(" ");
            const online = connected === "1";
            link.textContent = online ? "Room connected" : "Room disconnected";
            link.dataset.offline = String(!online);
            connection.textContent = online ? "Disconnect" : "Reconnect";
            byId("remoteInput").disabled = input !== "1";
            byId("handheld").disabled = power !== "1";
            drop.disabled = !online || power !== "1" || armed === "1";
            drop.textContent = armed === "1" ? "Dropping next reply" : "Drop reply";
            tvLink.value = cec;
            tvLink.disabled = editable !== "1";
            tvLink.title = tvLink.disabled
                ? "Available when the room is ready"
                : "Choose when the Denon follows TV power";
            tvLink.dataset.active = String(cec !== "independent");
            test.hidden = !outlet.length;
            test.dataset.active = String(mode !== "normal");
            test.textContent = mode === "normal" ? "Switch test" : outlet.options[slot].text + " | " + mode;
            reported = true;
            return false;
        },
        enable(ready) {
            panel.disabled = !ready || !reported;
        },
        reset() {
            clearDraft();
            readings.reset();
            reported = false;
            panel.disabled = true;
            link.textContent = "Simulated room";
            delete link.dataset.offline;
            connection.textContent = "Disconnect";
            drop.textContent = "Drop reply";
            tvLink.value = "independent";
            delete tvLink.dataset.active;
            test.hidden = fault.hidden = true;
            test.setAttribute("aria-expanded", "false");
            outlet.replaceChildren();
            response.value = "normal";
        },
    };
}
