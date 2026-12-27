/* global byId, decode */
/* exported bindWifiEntry */

// Virtual PC editor. The P4 and PC share the same blank template asset.
// The PC only saves bytes to a file. Parsing and approval happen on the dial.
function bindWifiEntry(refresh) {
    const panel = byId("wifiEntry"),
        editor = byId("wifiEditor"),
        edit = byId("editWifi");
    const text = byId("entryText"),
        file = byId("entryFile");
    const blank = new TextDecoder().decode(decode("entry-template"));
    byId("blankWifi").download = "wifi_password_entry.json";
    byId("blankWifi").href = "data:application/json;base64," + byId("entry-template").textContent;

    function show(open) {
        text.value = open ? blank : "";
        file.value = "";
        edit.textContent = open ? "Cancel edit" : "Edit Wi-Fi";
        edit.setAttribute("aria-expanded", String(open));
        editor.hidden = !open;
        byId("ejectEmpty").hidden = open;
    }
    edit.onclick = () => {
        show(editor.hidden);
        refresh();
        if (!editor.hidden) text.focus();
    };
    byId("fillWifi").onclick = () => {
        text.value = new TextDecoder().decode(decode("app-wifi"));
        file.value = "";
        text.focus();
    };
    byId("loadWifi").onclick = () => {
        file.value = "";
        file.click();
    };
    file.onchange = async () => {
        const chosen = file.files[0];
        if (!chosen) return;
        try {
            if (chosen.size > 1024) throw Error();
            const json = await chosen.text();
            if (!editor.hidden && file.files[0] === chosen) text.value = json;
        } catch {
            byId("offer").textContent = "Choose a readable JSON file up to 1 KiB.";
        }
    };
    return {
        get editing() {
            return !editor.hidden;
        },
        bytes() {
            const bytes = new TextEncoder().encode(text.value);
            if (bytes.length > 1024) throw Error("Wi-Fi settings must fit in 1 KiB.");
            return bytes;
        },
        controls(visible, enabled) {
            if (!visible && !editor.hidden) show(false);
            panel.hidden = !visible;
            panel.inert = !enabled;
        },
    };
}
