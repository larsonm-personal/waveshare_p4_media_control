/* exported displayFields */

// Keep the optional theme roles, type sizes and shape settings in the JSON draft.
function displayFields(root) {
    root.innerHTML = `
        <div class="displayGrid">
            <label>Screen off (seconds)
                <input name="dark_after_seconds" type="number" min="1" max="3600" required>
            </label>
            <label>Deep sleep (minutes)
                <input name="deep_sleep_after_minutes" type="number" min="1" max="1440" required>
            </label>
            <label>Smallest remote button at 1x (px)
                <input name="remote_min_button_px" type="number" min="1" max="466" required>
            </label>
        </div>
        <div class="displayGrid switches">
            <label><input type="checkbox" name="elapsed_time">Elapsed time</label>
            <label><input type="checkbox" name="volume_ring">Volume ring</label>
            <label><input type="checkbox" name="show_audio">Audio format</label>
            <label><input type="checkbox" name="show_video">Video format</label>
        </div>
        <div class="displayGrid palette">
            <label><input type="color" value="#000000" name="text">Text</label>
            <label><input type="color" value="#000000" name="secondary">Secondary</label>
            <label><input type="color" value="#000000" name="accent">Accent</label>
            <label><input type="color" value="#000000" name="warning">Warning</label>
        </div>`;
    const inputs = [...root.querySelectorAll("input")];
    return {
        title: "Display settings",
        guide: "Deep sleep must start at or after screen off. Lower the remote button size to see more keys. The theme also applies to LAN admin.",
        jsonGuide:
            "Edit the display object only. Font sizes in pixels are 16/18/20 for labels, 18/20/22/24 for scenes and 36/48 for the readout.",
        fill(value) {
            for (const input of inputs) {
                const item = input.type === "color" ? value.theme.colors[input.name] : value[input.name];
                if (input.type === "checkbox") {
                    if (typeof item !== "boolean") throw Error();
                    input.checked = item;
                } else {
                    if (input.type === "color" ? !/^#[0-9a-f]{6}$/i.test(item) : !Number.isInteger(item))
                        throw Error();
                    input.value = item;
                }
            }
        },
        write(draft) {
            for (const input of inputs) {
                if (input.type === "color") draft.theme.colors[input.name] = input.value.toUpperCase();
                else draft[input.name] = input.type === "checkbox" ? input.checked : input.valueAsNumber;
            }
        },
        problem() {
            const value = (name) => root.querySelector("[name=" + name + "]").valueAsNumber;
            if (!root.hidden && value("deep_sleep_after_minutes") * 60 < value("dark_after_seconds"))
                return "The puck rejected these timers. Deep sleep must start at or after screen off.";
            return "The puck rejected this edit. Check the timers, button size, theme and JSON. Your saved settings are unchanged.";
        },
    };
}
