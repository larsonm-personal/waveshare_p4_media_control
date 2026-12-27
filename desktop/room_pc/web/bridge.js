// Only the Windows host loads this adapter. The standalone monitor stays offline.
window.roomPc = (() => {
    let version,
        previous,
        timer,
        saving = false;
    const notify = (message) => parent.postMessage({ storage: message }, location.origin);
    const headers = { "X-Puck": "1" };
    return {
        async restore(image, takeSnapshot) {
            const response = await fetch("/api/boot", { headers });
            if (!response.ok) throw Error("Cannot open saved settings. Reopen Media Puck.");
            version = response.headers.get("ETag");
            const saved = new Uint8Array(await response.arrayBuffer());
            if (saved.length) {
                if (saved.length !== 0x14000) throw Error("Unexpected settings size.");
                image.set(saved, 0x9000);
            }
            previous = image.slice(0x9000, 0x1d000);
            const observed = location.search === "?room" ? parent.roomSnapshot : null;
            if (location.search === "?room" && !observed)
                throw Error("Use Open simulator on the room page to copy readings.");
            timer = setInterval(takeSnapshot, 10000);
            window.addEventListener("message", (event) => {
                if (event.source === parent && event.origin === location.origin && event.data === "save")
                    takeSnapshot();
            });
            return observed;
        },
        async save(settings) {
            if (saving) return;
            if (settings.every((byte, i) => previous[i] === byte)) {
                notify("Up to date");
                return;
            }
            saving = true;
            try {
                const response = await fetch("/api/save", {
                    method: "POST",
                    body: settings,
                    headers: { ...headers, "If-Match": version },
                });
                if (response.status === 409) {
                    clearInterval(timer);
                    notify("Another tab saved first. Reload to continue.");
                    return;
                }
                if (!response.ok) throw Error();
                version = (await response.json()).revision;
                previous = settings;
                notify("Settings saved");
            } catch {
                notify("Save failed. Check the connection.");
            } finally {
                saving = false;
            }
        },
    };
})();
