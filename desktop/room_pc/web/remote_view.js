/* exported setupHandsets */
/* global el, api, RemoteFace, remoteViewport, show, write, report, sendInput */
"use strict";

// This dialog is for live taps. Layout edits always use the inert editor.
function setupHandsets(chooseRemote) {
    const dialog = el("handsetDialog");
    const device = el("handsetDevice");
    const face = el("handsetFace");
    const open = el("openHandsets");
    const shortcuts = Array.from(document.querySelectorAll("[data-equipment]"), (row) => {
        const button = el("handsetShortcut").content.firstElementChild.cloneNode(true);
        button.dataset.handset = row.dataset.equipment;
        row.append(button);
        return { button, name: row.querySelector("h3").textContent };
    });
    const views = new Map();
    let profiles, revision, version, role, pending, timer;

    function clear() {
        clearTimeout(timer);
        pending = null;
        show("handsetToast", false);
        face.querySelector(".selected")?.classList.remove("selected");
    }

    function toast(message) {
        write("handsetToast", message);
        show("handsetToast", true);
    }

    function press(region) {
        clear();
        RemoteFace.select(face, region);
        pending = { handset: role, revision, version };
    }

    async function release({ x, y }) {
        const input = pending;
        if (input.version !== version) {
            toast("Room changed. Tap again.");
        } else {
            toast("Sending...");
            const message = await sendInput({ ...input, x, y });
            if (input !== pending) return;
            toast(message || "Room busy");
        }
        timer = setTimeout(clear, 1300);
    }

    const viewport = remoteViewport(el("handsetScroll"), face, el("handsetThumb"), el("handsetZoom"), {
        press,
        cancel: clear,
        release,
    });

    function leave() {
        viewport.reset();
        clear();
        if (role) views.set(role, viewport.save());
        role = null;
        face.replaceChildren();
    }

    function draw() {
        leave();
        role = device.value;
        const profile = profiles[role];
        device.title = profile.name;
        RemoteFace.draw(face, profile);
        for (const key of profile.buttons) RemoteFace.add(face, key, "key");
        viewport.restore(views.get(role));
    }

    function close() {
        leave();
        dialog.close();
    }

    async function launch(requested) {
        if (open.disabled) return;
        open.disabled = true;
        try {
            if (!profiles) {
                const data = await api("remote-view", {});
                if (data.revision !== revision) throw Error("Remote changed. Try again.");
                profiles = data.profiles;
                device.replaceChildren();
                for (const [name, p] of Object.entries(profiles)) device.add(new Option(p.name, name));
            }
            if (requested) device.value = requested;
            dialog.showModal();
            draw();
        } catch (error) {
            report("status", error.message, true);
        } finally {
            open.disabled = false;
        }
    }

    device.onchange = draw;
    el("closeHandsets").onclick = close;
    dialog.oncancel = close;
    open.onclick = () => launch();

    // Cache artwork only while the installed maps, routes and links still match.
    return (frame) => {
        version = frame?.version;
        const installed = frame?.handsets;
        if (revision === installed?.revision) return;
        if (dialog.open) {
            close();
            report("status", "Remote changed. Reopen Full remotes.", true);
        }
        profiles = null;
        views.clear();
        revision = installed?.revision;
        const roles = installed?.roles ?? [];
        open.hidden = roles.length === 0;
        show("discCard", roles.includes("disc"));
        for (const { button, name } of shortcuts) {
            const target = button.dataset.handset;
            const active = roles.includes(target);
            button.hidden = !frame;
            button.classList.toggle("chooseHandset", !active);
            button.title = (active ? "View full remote for " : "Choose remote for ") + name;
            button.setAttribute("aria-label", button.title);
            button.onclick = active ? () => launch(target) : () => chooseRemote(target);
        }
    };
}
