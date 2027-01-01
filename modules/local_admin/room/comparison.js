/* global action, el, report, saveFile, show, write */
/* exported setupComparison */

"use strict";

// Only an explicit click takes a reading. The three samples live in this tab.
function setupComparison(prefix, device, check) {
    const samples = [];
    const read = el(prefix + "Read");
    const reset = el(prefix + "Reset");
    const steps = ["Read original", "Read change", "Check restore"];

    function availableKeys() {
        const original = samples[0].settings;
        return Object.keys(original).filter(
            (key) => !check.contextOnly.includes(key) && original[key].value !== undefined,
        );
    }

    function draw() {
        reset.hidden = !samples.length;
        read.hidden = samples.length === steps.length || (samples.length > 0 && !availableKeys().length);
        read.textContent = steps[samples.length] || steps[0];
        show(prefix + "Results", samples.length > 0);
        if (!samples.length) return;
        const { settings, labels } = samples[0];
        write(prefix + "Route", check.route(samples[0]).filter(Boolean).join(" | "));

        const table = el(prefix + "Rows");
        table.replaceChildren();
        for (const [key, original] of Object.entries(settings)) {
            const label = document.createElement("th");
            label.colSpan = 3;
            label.textContent = labels[key];
            label.title = key;
            table.insertRow().append(label);
            const row = table.insertRow();
            for (const index of steps.keys()) {
                const result = samples[index]?.settings[key];
                const cell = row.insertCell();
                const value = result?.value ?? result?.issue ?? "-";
                cell.textContent = typeof value === "boolean" ? (value ? "On" : "Off") : value;
                if (result?.issue) cell.className = "missing";
                else if (changed(original, result)) cell.className = "different";
            }
        }
    }

    // A TV can return the same level as 30 and "30". A missing value proves nothing.
    function changed(a, b) {
        return a?.value !== undefined && b?.value !== undefined && String(a.value) !== String(b.value);
    }

    function outcome() {
        const [before, test, after] = samples.map((s) => s.settings);
        const keys = availableKeys();
        if (!keys.length)
            return "No settings reported. Leave the " + device + " unchanged and save the report.";
        if (!test) return "Note the original value, change one setting on the " + device + " and read again.";
        const diff = keys.filter((k) => changed(before[k], test[k]));
        const names = diff.map((key) => samples[0].labels[key]).join(", ");
        const message = names ? names + " changed." : "No measurable change.";
        if (!after) return message + " Restore the original value on the " + device + ", then check it.";
        if (keys.some((k) => changed(before[k], after[k])))
            return "A reading still differs. Check the original value on the " + device + ".";
        if (!diff.length) return message + " Check the " + device + " menu directly.";
        if (diff.some((k) => after[k]?.value === undefined))
            return "Missing final reading. Check the original value on the " + device + ".";
        return (
            names + " changed and returned to the original reading." + (check.reminder?.(samples[0]) || "")
        );
    }

    action(prefix + "Read", prefix + "Status", "Reading the " + device + "...", async () => {
        reset.disabled = true;
        check.lock?.(true, true);
        try {
            const sample = await check.read(samples.at(-1));
            const first = samples[0];
            if (first && JSON.stringify(check.context(first)) !== JSON.stringify(check.context(sample)))
                throw Error(
                    check.mismatch +
                        " Check the original setup and restore any change there before starting over.",
                );
            samples.push(sample);
            draw();
            return outcome();
        } finally {
            reset.disabled = false;
            check.lock?.(samples.length > 0, read.hidden);
        }
    });
    reset.onclick = () => {
        samples.length = 0;
        check.reset?.();
        report(prefix + "Status", "");
        draw();
    };
    el(prefix + "Save").onclick = () => {
        const { name, data } = check.export(samples);
        data.write_tested = false;
        data.readings.forEach((reading, index) => {
            reading.step = ["original", "changed", "restored"][index];
        });
        saveFile(name, JSON.stringify(data, null, 2) + "\n", "application/json");
    };
}
