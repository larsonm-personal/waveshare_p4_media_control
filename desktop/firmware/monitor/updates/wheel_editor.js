/* global bindDriveHandsets, byId, decode */
/* exported bindWheelEditor */

// The emulator supplies the contents and FAT attributes. Keep edits on the
// virtual PC until Save. Validation and activation belong to the P4.
function bindWheelEditor(refresh) {
    const panel = byId("wheelFiles"),
        editor = byId("wheelEditor"),
        edit = byId("editWheel");
    const menu = byId("wheelFile"),
        text = byId("wheelText"),
        load = byId("wheelInput");
    const hint = byId("wheelHint"),
        download = byId("saveWheel"),
        pair = byId("showPair");
    const files = new Map(),
        edits = new Map();
    const account = "home_assistant.jsonc",
        token = "home_assistant_token_entry.json";
    const isAccount = (name) => name === account || name === token;
    const limit = (name) => {
        if (name.startsWith("remotes/")) return name.endsWith(".svg") ? 128 : 64;
        return name === token ? 2 : 8;
    };
    const asset = (id) => new TextDecoder().decode(decode(id));
    const liveName = (name) => name.replace(".template.jsonc", ".jsonc");
    const templateName = (name) => name.replace(".jsonc", ".template.jsonc");
    const live = document.createElement("optgroup"),
        templates = document.createElement("optgroup");
    live.label = "Live settings";
    templates.label = "Read-only templates";
    const entries = document.createElement("optgroup");
    entries.label = "One-time entry";
    menu.append(live, templates, entries);

    const picker = bindDriveHandsets(JSON.parse(asset("handset-choices")), text, hint, (value, files) => {
        for (const [name, body] of files) edits.set(name, body);
        text.value = value;
        change(value);
    });

    function describe() {
        const entry = files.get(menu.value);
        if (!entry) return;
        // Only the empty form should ever get a download URL.
        const secret = menu.value === token;
        download.download = menu.value.split("/").at(-1);
        download.textContent = secret ? "Blank form" : "Download";
        download.href =
            "data:text/plain;charset=utf-8," + encodeURIComponent(secret ? entry.content : text.value);
        const modified = [...edits.keys()];
        hint.textContent = entry.locked
            ? "Read-only. Copying replaces this file's live draft."
            : modified.length
              ? "Edited | " + modified.join(", ")
              : "Edit here or open a file from your computer. Switch files to edit more.";
        if (isAccount(menu.value)) {
            hint.textContent =
                "Test tokens only. The sample fills both HA files. " +
                (modified.length ? hint.textContent : "The token entry resets on eject.");
        }
        for (const option of [...live.children, ...entries.children]) {
            option.textContent = option.value + (edits.has(option.value) ? " *" : "");
        }
    }
    function select(name) {
        const entry = files.get(name);
        if (!entry) return;
        menu.value = name;
        text.readOnly = entry.locked;
        text.setAttribute("aria-label", name);
        text.value = edits.get(name) ?? entry.content;
        text.scrollTop = 0;
        load.value = "";
        picker(name === "room.jsonc");
        pair.hidden = name === token;
        byId("fillHa").hidden = !isAccount(name);
        byId("loadWheel").textContent = name === token ? "Open .json..." : "Open .jsonc...";
        pair.textContent = entry.locked ? "View live file" : "View template";
        byId("loadWheel").hidden = entry.locked;
        byId("copyTemplate").hidden = !entry.locked;
        describe();
    }
    function change(value) {
        if (value === files.get(menu.value).content) edits.delete(menu.value);
        else edits.set(menu.value, value);
        describe();
        refresh();
    }
    function close() {
        edits.clear();
        picker(false);
        editor.hidden = true;
        text.value = load.value = "";
        download.removeAttribute("href");
        edit.setAttribute("aria-expanded", "false");
        edit.textContent = "Edit settings";
    }
    edit.onclick = () => {
        if (editor.hidden) {
            editor.hidden = false;
            edit.setAttribute("aria-expanded", "true");
            edit.textContent = "Cancel edit";
            select(live.firstElementChild.value);
        } else close();
        refresh();
    };
    menu.onchange = () => select(menu.value);
    pair.onclick = () => select(text.readOnly ? liveName(menu.value) : templateName(menu.value));
    text.oninput = () => change(text.value);
    byId("fillHa").onclick = () => {
        edits.set(account, asset("ha-example"));
        edits.set(token, asset("ha-example-entry"));
        select(menu.value);
        refresh();
    };
    byId("copyTemplate").onclick = () => {
        const content = text.value;
        select(liveName(menu.value));
        text.value = content;
        change(content);
        text.focus();
    };
    byId("loadWheel").onclick = () => {
        load.value = "";
        load.click();
    };
    load.onchange = async () => {
        const file = load.files[0];
        if (!file) return;
        try {
            if (file.size > limit(menu.value) * 1024) throw Error();
            const value = await file.text();
            if (load.files[0] !== file || editor.hidden) return;
            text.value = value;
            change(value);
        } catch {
            hint.textContent = "Choose a readable file up to " + limit(menu.value) + " KiB.";
        }
    };
    return {
        clear() {
            close();
            files.clear();
            live.replaceChildren();
            templates.replaceChildren();
            entries.replaceChildren();
        },
        add(line) {
            const match =
                /^OTA doc ((?:pages\/(?:setup\/)?)?[a-zA-Z_]+(?:\.template)?\.jsonc) (ro|rw) (.+)$/.exec(
                    line,
                );
            if (!match) return;
            const [, name, mode, body] = match;
            const locked = mode === "ro";
            const content = JSON.parse(body);
            files.set(name, { content, locked });
            if (name === account) {
                files.set(token, { content: asset("ha-entry-template"), locked: false });
                entries.append(new Option(token, token));
            }
            (locked ? templates : live).append(new Option(name, name));
            byId("fileCount").textContent =
                live.childElementCount +
                " live files | " +
                templates.childElementCount +
                " read-only templates";
        },
        get editing() {
            return !editor.hidden;
        },
        get count() {
            return edits.size;
        },
        bytes() {
            const encoder = new TextEncoder();
            const accountEdits = [...edits.keys()].filter(isAccount);
            if (accountEdits.length && accountEdits.length !== edits.size)
                throw Error("Save Home Assistant separately from other settings.");
            for (const [name, value] of edits)
                if (encoder.encode(value).length > limit(name) * 1024)
                    throw Error(name + " must fit in " + limit(name) + " KiB.");
            return encoder.encode(JSON.stringify(Object.fromEntries(edits)));
        },
        controls(visible, enabled) {
            if (!visible && !editor.hidden) close();
            panel.hidden = !visible || !live.childElementCount;
            panel.inert = !enabled;
        },
    };
}
