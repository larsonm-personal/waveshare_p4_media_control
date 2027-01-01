/* exported setupHandsets */
/* global el, api, RemoteFace, remoteViewport, show, write, report, sendInput, current, display */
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
    let profiles, revision, version, role, pending, timer, mounted, loading;
    let queued, saveTimer, opening;

    function changed(view) {
        if (!role) return;
        queued = { role, revision, view };
        views.set(role, { view, saving: true });
        clearTimeout(saveTimer);
        saveTimer = setTimeout(flush, 250);
    }

    async function flush() {
        if (!queued) return;
        const edit = queued;
        queued = null;
        const previous = current;
        try {
            const data = await api("remote-position", edit);
            if (current === previous) display(data);
        } catch (error) {
            report("status", error.message, true);
        } finally {
            const entry = views.get(edit.role);
            if (entry?.view === edit.view) entry.saving = false;
        }
    }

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
        pending = { input: { handset: role, revision, version } };
    }

    async function release({ x, y }) {
        const contact = pending;
        if (!contact?.input) return;
        const input = contact.input;
        contact.input = null;
        if (input.version !== version || input.revision !== revision || input.handset !== role) {
            toast("Room changed. Tap again.");
        } else {
            toast("Sending...");
            const message = await sendInput({ ...input, x, y }, (note, finished) => {
                if (contact !== pending) return;
                contact.tracking = true;
                toast(note);
                clearTimeout(timer);
                timer = setTimeout(clear, finished ? 3200 : 9000);
            });
            if (contact !== pending || contact.tracking) return;
            toast(message || "Check the device before pressing again.");
        }
        timer = setTimeout(clear, 1300);
    }

    const viewport = remoteViewport(el("handsetScroll"), face, el("handsetThumb"), el("handsetZoom"), {
        press,
        cancel: clear,
        release,
        changed,
    });

    function syncViews(saved) {
        for (const [name, view] of Object.entries(saved)) {
            const entry = views.get(name);
            if (entry?.saving) continue; // Keep the local gesture ahead of older polls.
            const old = entry?.view;
            if (old?.scale === view.scale && old.x === view.x && old.y === view.y) continue;
            views.set(name, { view });
            if (role === name) viewport.restore(view);
        }
    }

    function saveNow() {
        if (role) viewport.capture();
        flush();
    }
    window.addEventListener("pagehide", saveNow);
    document.addEventListener("visibilitychange", () => {
        if (document.hidden) saveNow();
    });

    function leave() {
        saveNow();
        viewport.reset();
        clear();
        role = null;
        face.replaceChildren();
    }

    function draw() {
        leave();
        role = device.value;
        const profile = profiles[role];
        device.title = profile.name;
        const area = RemoteFace.draw(face, profile, true);
        for (const key of profile.buttons) RemoteFace.add(face, key, "key");
        viewport.restore(views.get(role)?.view, area);
    }

    function close() {
        opening = undefined;
        leave();
        dialog.close();
    }

    async function loadProfiles() {
        if (profiles) return;
        // A pan or another viewer update can arrive while the first
        // download is in flight. Share it only within this installation.
        if (loading) {
            await loading;
            return;
        }
        const request = api("remote-view", {}).then((data) => {
            if (loading !== request || data.revision !== revision) throw Error("Remote changed. Try again.");
            profiles = data.profiles;
            device.replaceChildren();
            for (const [name, p] of Object.entries(profiles)) device.add(new Option(p.name, name));
        });
        loading = request;
        try {
            await request;
        } finally {
            if (loading === request) loading = undefined;
        }
    }

    async function launch(requested) {
        if (dialog.open) return;
        // Closing during the download retires this visit. A subsequent
        // visit can use the same download without inheriting its selection.
        const visit = {};
        opening = visit;
        device.disabled = true;
        show("handsetLoading", true);
        show("handsetWindow", false);
        show("handsetZoom", false);
        dialog.showModal();
        try {
            await loadProfiles();
            if (opening !== visit || !dialog.open) return;
            if (requested) device.value = requested;
            device.disabled = false;
            show("handsetLoading", false);
            show("handsetWindow", true);
            show("handsetZoom", true);
            draw();
        } catch (error) {
            if (opening !== visit) return;
            close();
            report("status", error.message, true);
        }
    }

    device.onchange = draw;
    el("closeHandsets").onclick = close;
    dialog.oncancel = (event) => {
        event.preventDefault();
        close();
    };
    open.onclick = () => launch();

    // Cache artwork only while the installed maps, routes and links still match.
    function update(frame) {
        version = frame?.version;
        const installed = frame?.handsets;
        if (revision === installed?.revision) {
            syncViews(installed?.views ?? {});
            return;
        }
        if (dialog.open) {
            close();
            report("status", "Remote changed. Reopen Full remotes.", true);
        }
        profiles = null;
        loading = undefined;
        views.clear();
        syncViews(installed?.views ?? {});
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
    }

    return async (frame, handset) => {
        update(frame);
        const previous = mounted;
        mounted = handset;
        if (!handset || (handset === previous && profiles)) return;
        const { art, role: target, width, x, y } = handset;
        try {
            if (!profiles) {
                art.replaceChildren();
                await loadProfiles();
                // A newer viewport may already own this same SVG group.
                if (mounted !== handset) return;
            }
            const profile = profiles[target];
            if (!art.firstChild || previous?.role !== target) {
                RemoteFace.artwork(art, profile);
                for (const key of profile.buttons) RemoteFace.add(art, key, "key");
            }
            art.setAttribute(
                "transform",
                "translate(" + x + "," + y + ") scale(" + width / profile.image.width + ")",
            );
        } catch (error) {
            report("status", error.message, true);
        }
    };
}
