/* global byId */
/* exported bindDriveHandsets */

// The virtual PC only copies files and edits a room reference. Never render
// imported SVG here. The P4 checks the bytes actually saved on its drive.
function bindDriveHandsets(handsets, text, hint, save) {
    const picker = byId("stockHandset"),
        choose = byId("chooseHandset"),
        input = byId("handsetInput");
    const panel = byId("handsetPicker");
    picker.add(new Option("Choose a stock remote...", ""));
    for (const remote of handsets) picker.add(new Option(remote.name, remote.id));
    picker.onchange = () => {
        choose.disabled = !picker.value;
    };

    function use(remote, files = []) {
        if (panel.hidden || !remote) return;
        const header = text.value.match(/^(?:\/\/[^\n]*\n)*/)[0];
        let value = text.value;
        try {
            const room = JSON.parse(value.slice(header.length));
            const object = (v) => v && typeof v === "object" && !Array.isArray(v);
            if (!object(room)) throw Error();
            room.remotes ??= {};
            if (!object(room.remotes)) throw Error();
            const choice = (room.remotes[remote.device] ??= { mode: "ip_only" });
            if (!object(choice)) throw Error();
            if (choice.profile !== remote.id || choice.revision !== remote.revision) {
                choice.profile = remote.id;
                choice.revision = remote.revision;
                value = header + JSON.stringify(room, null, 2) + "\n";
            } else if (!files.length) {
                hint.textContent = remote.name + " is already selected.";
                return;
            }
        } catch {
            hint.textContent =
                "Check the room draft. For JSON with inline comments, edit the profile and revision directly.";
            return;
        }
        save(value, files);
        hint.textContent = files.length
            ? "Ready to copy both files to remotes/" + remote.id + "/. Existing files there will be replaced."
            : remote.name + " selected in the draft. Existing routes and keys are preserved.";
    }
    choose.onclick = () => use(handsets.find((choice) => choice.id === picker.value));
    byId("openHandset").onclick = () => {
        input.value = "";
        input.click();
    };
    input.onchange = async () => {
        const files = [...input.files];
        const map = files.find((file) => file.name === "profile.jsonc");
        const face = files.find((file) => file.name === "face.svg");
        if (files.length !== 2 || !map || !face || map.size > 65536 || face.size > 131072) {
            hint.textContent = "Choose profile.jsonc (up to 64 KiB) and face.svg (up to 128 KiB) together.";
            return;
        }
        try {
            // Keep the exact UTF-8 bytes (including a BOM) for the drawing checksum.
            const decodeFile = async (file) =>
                new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(await file.arrayBuffer());
            const [source, svg] = await Promise.all([decodeFile(map), decodeFile(face)]);
            if (input.files[0] !== files[0]) return;
            const remote = JSON.parse(source.replace(/^\s*\/\/.*$/gm, ""));
            if (
                typeof remote.id !== "string" ||
                !/^[a-z0-9_-]{1,64}$/.test(remote.id) ||
                !["receiver", "tv", "disc", "shield"].includes(remote.device) ||
                !Number.isInteger(remote.revision)
            )
                throw Error();
            const path = "remotes/" + remote.id + "/";
            picker.value = "";
            choose.disabled = true;
            use(remote, [
                [path + "profile.jsonc", source],
                [path + "face.svg", svg],
            ]);
        } catch {
            if (input.files[0] === files[0])
                hint.textContent =
                    "Check the profile ID, device, revision and UTF-8 files. Use full lines for // comments.";
        }
    };
    return (visible) => {
        panel.hidden = !visible;
        input.value = picker.value = "";
        choose.disabled = true;
    };
}
