/* global byId */
/* exported usbEditor */
"use strict";

// This panel is local to the emulator. Treat SVG and JSONC alike as plain text.
// Only the firmware can validate a layout or install an edited room.
function usbEditor(send) {
    const dialog = byId("info");
    const file = byId("usbFile");
    const text = byId("usbText");
    const save = byId("usbSave");
    const status = byId("usbStatus");
    const staged = new Map();
    const restore = byId("usbRestore");
    let version, files, busy, repairs, stopped;
    function handset() {
        return file.value.startsWith("remotes/") ? file.value.split("/")[1] : undefined;
    }

    function decode(data) {
        return Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
    }
    function encode(bytes) {
        let binary = "";
        for (let i = 0; i < bytes.length; i += 8192)
            binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
        return btoa(binary);
    }
    function message(value, warning = false) {
        status.textContent = value;
        status.classList.toggle("warning", warning);
    }
    function controls(waiting = false) {
        busy = waiting;
        const off = busy || !version;
        file.disabled = off;
        text.readOnly = off || stopped || file.value.includes(".template.");
        byId("usbReplace").disabled = text.readOnly;
        byId("usbPair").disabled = off || stopped;
        restore.hidden = !repairs?.has(handset());
        restore.disabled = off || stopped || staged.size > 0;
        byId("usbDownload").disabled = off;
        byId("usbClose").disabled = busy;
        save.disabled = off || stopped || !staged.size;
    }
    function show() {
        const data = staged.get(file.value) ?? files.get(file.value);
        text.value = new TextDecoder("utf-8", { ignoreBOM: true }).decode(decode(data));
        controls();
        const count = staged.size;
        message(count ? count + (count === 1 ? " unsaved file" : " unsaved files") : "");
    }
    function list(selected) {
        const names = [...new Set([...files.keys(), ...staged.keys()])].sort();
        file.replaceChildren(...names.map((name) => new Option(name, name)));
        if (names.includes(selected)) file.value = selected;
        show();
    }
    function stage(name, data) {
        if (files.get(name) === data) staged.delete(name);
        else staged.set(name, data);
    }
    function load(result) {
        if (!dialog.open) return;
        if (result.error) {
            stopped = Boolean(result.stopped);
            controls();
            message(result.error, true);
        } else if (result.saved || result.restore) {
            dismiss();
        } else if (!result.files?.length) {
            controls();
            message("No USB files are available. Restart the puck and try again.", true);
        } else {
            version = result.version;
            repairs = new Set(result.repairs);
            files = new Map(result.files);
            list("room.jsonc");
        }
    }
    byId("help").onclick = () => {
        dialog.showModal();
        controls(true);
        message("Reading the emulated drive...");
        send({ type: "usb", action: "read" });
    };
    file.onchange = show;
    text.oninput = () => {
        stage(file.value, encode(new TextEncoder().encode(text.value)));
        controls();
        message(staged.size ? "Unsaved changes" : "");
    };
    byId("usbDownload").onclick = () => {
        const data = decode(staged.get(file.value) ?? files.get(file.value));
        const link = document.createElement("a");
        link.download = file.value.split("/").at(-1);
        link.href = URL.createObjectURL(new Blob([data], { type: "application/octet-stream" }));
        link.click();
        setTimeout(() => URL.revokeObjectURL(link.href), 1000);
    };
    const upload = byId("usbUpload");
    const pair = byId("usbHandset");
    byId("usbReplace").onclick = () => upload.click();
    byId("usbPair").onclick = () => pair.click();
    async function importFiles(input) {
        const incoming = Array.from(input.files);
        input.value = "";
        if (!incoming.length) return;
        let names = [file.value];
        if (input === pair) {
            const expected = ["face.svg", "profile.jsonc"];
            if (
                incoming.length !== 2 ||
                !expected.every((name) => incoming.some((item) => item.name === name))
            ) {
                message("Choose face.svg and profile.jsonc together.", true);
                return;
            }
            const id = window.prompt("New handset ID from profile.jsonc");
            if (id === null) return;
            if (!/^[a-z0-9_-]{1,64}$/.test(id)) {
                message("Use a valid lowercase handset ID.", true);
                return;
            }
            names = incoming.map((item) => "remotes/" + id + "/" + item.name);
            if (names.some((name) => files.has(name) || staged.has(name))) {
                message("Handset already present. Select each file to replace it.", true);
                return;
            }
        }
        for (const [index, item] of incoming.entries()) {
            const limit = names[index].endsWith("/profile.jsonc") ? 64 : 128;
            if (item.size > limit * 1024) {
                message(names[index] + " exceeds " + limit + " KiB.", true);
                return;
            }
        }
        controls(true);
        try {
            const data = await Promise.all(incoming.map((item) => item.arrayBuffer()));
            names.forEach((name, i) => stage(name, encode(new Uint8Array(data[i]))));
            list(names.find((name) => name.endsWith("profile.jsonc")) ?? names[0]);
        } catch {
            message("Cannot read the selected files.", true);
        } finally {
            controls();
        }
    }
    pair.onchange = () => importFiles(pair);
    upload.onchange = () => importFiles(upload);
    restore.onclick = () => {
        const id = handset();
        if (!repairs.has(id) || staged.size) return;
        if (
            !window.confirm(
                "Restore the original face.svg and profile.jsonc for " +
                    id +
                    " and restart the puck? Both edits will be lost. Download the files first to keep a copy.",
            )
        )
            return;
        controls(true);
        message("Restarting to restore the factory pair...");
        send({ type: "usb", action: "restore", version, id });
    };
    save.onclick = () => {
        const edit = { type: "usb", action: "write", version, files: [...staged] };
        if (JSON.stringify(edit).length > 3 * 1024 * 1024) {
            message("Too much data to save.", true);
            return;
        }
        controls(true);
        message("Saving and restarting...");
        send(edit);
    };
    // Clear the draft synchronously. A queued dialog close event may arrive
    // after a fast reopen and erase the newly loaded files.
    function dismiss() {
        dialog.close();
        text.value = "";
        file.replaceChildren();
        files = version = repairs = undefined;
        staged.clear();
    }
    function close() {
        if (!busy && (!staged.size || window.confirm("Discard unsaved USB edits?"))) dismiss();
    }
    byId("usbClose").onclick = close;
    dialog.oncancel = (event) => {
        event.preventDefault();
        close();
    };
    return { load };
}
