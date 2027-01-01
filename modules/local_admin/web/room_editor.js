/* exported roomFields */

// Bind to the public room document. Never rebuild a switch plan from the form.
function roomFields(root, { scenes }, live = false) {
    const grid = document.createElement("div");
    grid.className = "pageGrid room";
    root.replaceChildren(grid);
    let edits;
    function heading(text) {
        const title = document.createElement("p");
        title.textContent = text;
        grid.append(title);
    }
    function field(text, object, key, input, initial = object[key]) {
        const label = document.createElement("label");
        label.append(text, input);
        grid.append(label);
        input.required = true;
        input.value = initial;
        // Preserve omitted defaults (such as a zero delay) on unrelated edits.
        const present = Object.hasOwn(object, key);
        edits.push(() => {
            const value = input.type === "number" ? input.valueAsNumber : input.value;
            if (present || value !== initial) object[key] = value;
            else delete object[key];
        });
    }
    function number(text, object, key, min, max, step = 1) {
        const input = document.createElement("input");
        Object.assign(input, { type: "number", min, max, step });
        field(text, object, key, input, object[key] ?? 0);
    }
    return {
        title: "Room settings",
        guide: live
            ? "Use Scenes for inputs and actions, or Edit JSON for groups and switch targets. Set the receiver limit under Volume limit."
            : "Startup and volume limits apply to the simulator. Use Edit JSON to change switch targets or sub-scenes.",
        jsonGuide:
            "Edit the room object only. Use saved scene IDs or off. Keep private Home Assistant links out of this file.",
        fill({ demo, scene_worker: worker, switches = {}, subscenes = {}, receiver_guard: guard }) {
            grid.replaceChildren();
            edits = [];
            if (!live) {
                const start = document.createElement("select");
                start.add(new Option("All off", "off"));
                for (const scene of scenes) start.add(new Option(scene.label, scene.id));
                const volume = demo.volume;
                field("Simulator startup", demo, "initial_scene", start);
                heading("Simulator volume");
                number("Minimum (dB)", volume, "min_db", -80, 0, 0.5);
                number("Maximum (dB)", volume, "max_db", -80, 0, 0.5);
            }
            heading("Scene changes");
            number("Total attempts", worker, "max_attempts", 1, 20);
            number("Timeout (ms)", worker, "timeout_ms", 125, 60000);
            const delayed = Object.values(subscenes).filter((group) =>
                Object.values(group.set).includes("on"),
            );
            if (guard || delayed.length) heading("Receiver timing");
            for (const group of delayed)
                number(group.label + " | delay after power on (ms)", group, "receiver_on_ms", 0, 60000);
            if (guard)
                number(
                    subscenes[guard.before_power_change].label + " | lead before power off (ms)",
                    guard,
                    "off_lead_ms",
                    0,
                    60000,
                );
            if (Object.keys(switches).length) heading("Switch labels");
            for (const [id, role] of Object.entries(switches))
                field(id, role, "label", document.createElement("input"));
        },
        write() {
            for (const apply of edits) apply();
        },
        problem() {
            if (live) return "Check the switch groups, attempts and timing. Saved settings are unchanged.";
            return "Check the startup scene, volume range, switch groups and delays. The minimum must be below the maximum. Saved settings are unchanged.";
        },
    };
}
