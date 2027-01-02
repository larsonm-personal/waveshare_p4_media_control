/* global byId */
/* exported sessionPanel */
"use strict";
function sessionPanel(send) {
    const fields = byId("sessionFields");
    const saved = byId("savedRooms");
    const result = byId("sessionResult");
    const file = byId("scriptFile");
    const name = byId("saveName");
    let active = false,
        opening = false;
    function show(text, warning = false) {
        result.textContent = text;
        result.classList.toggle("warning", warning);
    }
    function events(count) {
        return count === 1 ? "1 event" : count + " events";
    }
    function request(action, extra = {}) {
        if (!active) return;
        fields.disabled = true;
        if (action !== "list") show("Working...");
        send({ type: "session", action, ...extra });
    }
    function save(overwrite = false) {
        const id = name.value.trim().toLowerCase();
        if (!/^[a-z0-9][a-z0-9_-]{0,39}$/.test(id)) {
            show(
                "Use 1 to 40 letters or numbers, with hyphens or underscores after the first character.",
                true,
            );
            return;
        }
        name.value = id;
        request("save", { name: id, overwrite });
    }
    byId("sessions").ontoggle = (event) => {
        if (event.target.open && !fields.disabled) request("list");
    };
    byId("saveRoom").onclick = () => save();
    byId("resumeRoom").onclick = () => {
        if (
            saved.value &&
            window.confirm("Resume " + saved.value + "? Unsaved changes to this room will be lost.")
        )
            request("resume", { name: saved.value });
    };
    byId("cleanRoom").onclick = () => {
        if (
            window.confirm(
                "Start with a factory puck and new equipment? Unsaved changes will be lost. Named saves stay on this PC.",
            )
        )
            request("new");
    };
    byId("exportRoom").onclick = () => request("export");
    byId("replayRoom").onclick = () => file.click();
    file.onchange = async () => {
        const source = file.files[0];
        file.value = "";
        if (!source) return;
        try {
            if (source.size > 120000) throw Error();
            const script = JSON.parse(await source.text());
            if (script?.fixture !== "virtual-room/1") throw Error();
            request("replay", { script });
        } catch {
            show("Choose a virtual room JSON script up to 120 KB.", true);
        }
    };
    return {
        enable(ready) {
            active = ready;
            if (ready && opening) {
                opening = false;
                show("Room ready. Sign in to Webmin again.");
            }
            fields.disabled = !ready;
            if (ready && byId("sessions").open) request("list");
        },
        receive(message) {
            fields.disabled = !active;
            if (message.error) {
                show(message.error, true);
                return;
            }
            if (message.confirm) {
                if (window.confirm("Replace the private save " + name.value + "?")) save(true);
                else show("Save cancelled.");
                return;
            }
            if (message.names) {
                const previous = message.action === "save" ? name.value : saved.value;
                saved.replaceChildren(...message.names.map((id) => new Option(id, id)));
                if (!message.names.length) saved.add(new Option("No saved rooms", ""));
                if (message.names.includes(previous)) saved.value = previous;
                byId("resumeRoom").disabled = !saved.value;
                if (message.action === "save") show("Saved " + name.value + " on this PC.");
            }
            if (message.booting) {
                if (message.action === "new") name.value = "";
                else name.value = saved.value;
                opening = true;
                show("Starting room. Sign in to Webmin again.");
            }
            if (message.script) {
                const url = URL.createObjectURL(
                    new Blob([JSON.stringify(message.script)], { type: "application/json" }),
                );
                const link = document.createElement("a");
                link.href = url;
                link.download = "virtual-room.json";
                link.click();
                setTimeout(() => URL.revokeObjectURL(url), 1000);
                show("Downloaded an anonymous script with " + events(message.script.actions.length) + ".");
            }
            if (message.action === "replay")
                show("Matched " + events(message.count) + " over " + message.ms + " ms.");
        },
    };
}
