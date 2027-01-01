/* global api, el, setupComparison, show, value */

"use strict";

// Only the group goes to the server. Menu notes belong to this tab.
function setupPicture() {
    show("pictureCheck", true);
    const group = el("pictureGroup");
    const signal = el("pictureSignal");
    const notes = ["picturePreset", "pictureLabel", "pictureChoices"];

    const labels = {
        pictureMode: "Picture preset",
        truMotionMode: "TruMotion mode",
        truMotionJudder: "De-Judder",
        truMotionBlur: "De-Blur",
        superResolution: "Super Resolution",
        ai_Picture: "AI picture",
        backlight: "Backlight",
        brightness: "Brightness",
        peakBrightness: "Peak brightness",
        energySaving: "Energy saving",
        ai_Brightness: "AI brightness",
    };
    setupComparison("picture", "LG", {
        contextOnly: ["pictureMode"],
        async read() {
            const sample = await api("picture", { group: group.value });
            return { ...sample, labels, signal: signal.value };
        },
        context: (s) => [s.session, s.tv, s.receiver, s.signal, s.settings.pictureMode.value],
        mismatch: "Connection, source, signal or preset changed.",
        route({ tv, receiver: avr, signal }) {
            const route = [tv.model, tv.input || tv.app, signal];
            if (avr.input) route.push("Denon " + avr.input);
            if (avr.hdmi_in) route.push(["HDMI in", avr.hdmi_in, avr.hdr_in].filter(Boolean).join(" "));
            if (avr.hdmi_out) route.push(["HDMI out", avr.hdmi_out, avr.hdr_out].filter(Boolean).join(" "));
            return route;
        },
        reminder: (s) =>
            s.settings.pictureMode.issue || !s.signal ? " Confirm the preset and signal on the TV." : "",
        lock(groupLocked, signalLocked) {
            group.disabled = groupLocked;
            signal.disabled = signalLocked;
        },
        reset() {
            group.disabled = signal.disabled = false;
            for (const name of notes) el(name).value = "";
        },
        export(samples) {
            return {
                name: "lg-" + group.value + ".json",
                data: {
                    group: group.value,
                    menu: { preset: value(notes[0]), label: value(notes[1]), choices: value(notes[2]) },
                    signal_on_tv: samples[0].signal || null,
                    readings: samples.map(({ checked, tv, receiver, settings }) => ({
                        checked,
                        tv,
                        receiver,
                        settings,
                    })),
                },
            };
        },
    });
}

setupPicture();
