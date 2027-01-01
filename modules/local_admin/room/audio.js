/* global api, setupComparison */
/* exported compressionChoices */

"use strict";

// A retained level is worth recording even if the puck cannot change it.
function compressionChoices(reason) {
    if (!reason) return "All levels";
    if (reason === "No Auto") return "No Auto";
    const explanation = {
        "No LM": "Loudness unknown",
        "LM off": "Loudness off",
        "No DRC": "No control",
        Mode: "Listening mode",
        Format: "Audio format",
    };
    return "Blocked (" + (explanation[reason] || reason) + ")";
}

setupComparison("audio", "Denon", {
    contextOnly: ["choices", "channels", "hdmi_in", "hdr_in", "hdmi_out", "hdr_out"],
    async read(previous) {
        const sample = await api("denon-audio", { after_ms: previous?.signal_ms });
        sample.labels = {
            sound: "Listening mode",
            channels: "Input channels",
            hdmi_in: "HDMI in",
            hdr_in: "Range in",
            hdmi_out: "HDMI out",
            hdr_out: "Range out",
            compression: "Compression",
            loudness: "Loudness management",
            dynamic_eq: "Dynamic EQ",
            dynamic_volume: "Dynamic Volume",
            choices: "Puck compression options",
        };
        sample.settings.choices = { value: compressionChoices(sample.compression_limit) };
        return sample;
    },
    context: (s) => [s.session, s.input, s.codec, s.rate, s.settings.channels.value],
    mismatch: "Receiver, input, codec, channels or sample rate changed.",
    route: (s) => [s.model, s.input, s.codec, s.rate],
    export(samples) {
        const { model, input, codec, rate } = samples[0];
        return {
            name: "denon-audio.local.json",
            data: {
                model,
                input,
                codec,
                rate,
                readings: samples.map(({ checked, signal_ms, settings, compression_limit }) => ({
                    checked,
                    signal_ms,
                    settings,
                    compression_limit,
                })),
            },
        };
    },
});
