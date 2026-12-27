/* exported sceneFields */

// Edit references only. Definitions and the optional receiver guard belong to the room.
function sceneFields(root, { groups, bindings }) {
    const power = { on: "On", off: "Off", leave: "Leave as is" };
    const toggle = { "": "Leave as is", on: "On", off: "Off" };
    const fields = [
        ["label", "Tile name"],
        [
            "playback",
            "Player",
            { disc: "Blu-ray", shield: "Shield", roku: "Roku", phone: "Phone", none: "None" },
        ],
        ["tv", "TV power", power],
        ["tvInput", "Check LG input ID"],
        ["receiver", "Receiver power", power],
        ["input", "Receiver input"],
        [
            "mode",
            "Sound mode",
            {
                "": "Leave as is",
                auto: "Auto",
                stereo: "Stereo",
                direct: "Direct",
                "pure direct": "Pure Direct",
            },
        ],
        [
            "compression",
            "Compression",
            { "": "Leave as is", auto: "Auto", off: "Off", low: "Low", medium: "Medium", high: "High" },
        ],
        [
            "dynamic-volume",
            "Dynamic Volume",
            { "": "Leave as is", off: "Off", light: "Light", medium: "Medium", heavy: "Heavy" },
        ],
        ["dynamic-eq", "Dynamic EQ", toggle],
        ["loudness", "Loudness", toggle],
    ];
    // One selector per ordered entry plus an empty selector to append a group.
    // Preserve an omitted phase on unrelated edits, including after switching tabs.
    function phase(grid, scene, key, title) {
        const chosen = [...(scene[key] ?? [])];
        const block = document.createElement("div");
        block.className = "scenePhase";
        const heading = document.createElement("p");
        heading.textContent = title;
        grid.append(block);
        let edited = false;
        function render() {
            block.replaceChildren(heading);
            for (let i = 0; i <= chosen.length; ++i) {
                const value = chosen[i] ?? "";
                const picker = document.createElement("select");
                picker.setAttribute("aria-label", title + " " + (i + 1));
                picker.add(new Option(value ? "Remove this group" : "+ Add group", ""));
                for (const group of groups) {
                    if (chosen.includes(group.id) && group.id !== value) continue;
                    picker.add(new Option(group.label + " | " + group.id, group.id));
                }
                if (!value && picker.options.length === 1) break;
                if (value && !groups.some((g) => g.id === value))
                    picker.add(new Option("Unknown group | " + value, value));
                picker.value = value;
                picker.onchange = () => {
                    if (picker.value) chosen[i] = picker.value;
                    else chosen.splice(i, 1);
                    edited = true;
                    render();
                    // Removing the old select can detach it before the change bubbles.
                    block.dispatchEvent(new Event("input", { bubbles: true }));
                };
                block.append(picker);
            }
        }
        render();
        return (draft) => {
            if (edited) draft[key] = [...chosen];
        };
    }
    let panels;
    function panel(scene, index) {
        const tab = document.createElement("button"),
            grid = document.createElement("div");
        tab.type = "button";
        tab.textContent = scene.label;
        tab.onclick = () =>
            panels.forEach((item) => {
                item.tab.setAttribute("aria-pressed", String(item.tab === tab));
                item.grid.hidden = item.tab !== tab;
            });
        grid.className = "pageGrid sceneFields";
        const heading = document.createElement("p");
        heading.textContent = "Scene " + (index + 1) + " | " + scene.id;
        grid.append(heading);
        // Keep the named reference when a scene uses ensure. The firmware
        // supplies the field mapping and checks for conflicting goals.
        const names = new Map();
        for (const name of Object.keys(scene.ensure ?? {})) {
            const field = bindings[name];
            if (!field || names.has(field)) throw Error();
            names.set(field, name);
        }
        const controls = fields.map(([key, title, options]) => {
            const label = document.createElement("label");
            const input = document.createElement(options ? "select" : "input");
            input.name = key;
            const audio = !["label", "playback", "tv", "receiver", "input"].includes(key);
            const property = names.get(key) ?? (key === "tvInput" ? "tv.input" : undefined);
            const value = property
                ? (scene.ensure?.[property] ?? "")
                : ((audio ? scene.audio : scene)?.[key] ?? "");
            if (typeof value !== "string") throw Error();
            if (key === "compression" && scene.rules?.length) {
                // One compression goal per scene. Keep the rule intact on unrelated edits.
                input.add(new Option("By codec (Edit JSON)", ""));
                input.disabled = true;
            } else if (options) {
                for (const [code, name] of Object.entries(options)) input.add(new Option(name, code));
                input.value = value.toLowerCase();
                if (input.selectedIndex < 0) throw Error();
            } else {
                input.value = value;
                input.maxLength = 64;
                if (key === "tvInput") input.placeholder = "Blank skips the check";
                else if (key === "input") input.placeholder = "Leave as is";
                else
                    input.oninput = () => {
                        tab.textContent = input.value || "Untitled";
                    };
            }
            label.append(title, input);
            grid.append(label);
            return { key, property, input, audio, original: input.value };
        });
        const phases = groups.length
            ? [
                  phase(grid, scene, "before", "Before setup"),
                  phase(grid, scene, "after_route", "After routing"),
              ]
            : [];
        return { tab, grid, controls, phases };
    }
    return {
        title: "Scenes",
        guide: "An LG input ID waits for that port without switching it. Leave it blank to skip the check. Groups run in the order shown.",
        jsonGuide:
            "Keep one to four scenes and the IDs used by startup, tiles and shortcuts. After reordering, check that numbered and fixed tiles still select different scenes.",
        fill(value) {
            if (!Array.isArray(value) || !value.length || value.length > 4) throw Error();
            panels = value.map(panel);
            const tabs = document.createElement("div");
            tabs.className = "pageTabs sceneTabs";
            tabs.setAttribute("role", "group");
            tabs.setAttribute("aria-label", "Choose a scene");
            tabs.append(...panels.map((item) => item.tab));
            root.replaceChildren(tabs, ...panels.map((item) => item.grid));
            panels[0].tab.onclick();
        },
        write(draft) {
            panels.forEach(({ controls, phases }, index) => {
                const scene = draft[index];
                for (const apply of phases) apply(scene);
                for (const field of controls) {
                    const { key, property, input, audio } = field;
                    if (input.value === field.original) continue;
                    const target = property ? (scene.ensure ??= {}) : audio ? (scene.audio ??= {}) : scene;
                    if (input.value || key === "label") target[property ?? key] = input.value;
                    else delete target[property ?? key];
                    field.original = input.value;
                }
                if (scene.audio && !Object.keys(scene.audio).length) delete scene.audio;
                if (scene.ensure && !Object.keys(scene.ensure).length) delete scene.ensure;
            });
        },
        problem() {
            return "Check IDs, tiles, shortcuts and sub-scenes. An LG input check needs a port ID and TV power set to On or Leave as is. Clear input and audio choices if the receiver is off or left as is. Saved scenes are unchanged.";
        },
    };
}
