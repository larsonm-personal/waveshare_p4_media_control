// Public files start from a known, anonymous fixture. Never redact a
// private snapshot or copy the raw timeline, dial coordinates or payloads.
import { isDeepStrictEqual } from "node:util";
import { fixture } from "./sessions.mjs";
import { rehearsal } from "./rehearsal.mjs";

const inputs = ["MPLAY", "BD", "TV", "BT", "SAT/CBL"];
const apps = ["com.webos.app.hdmi1", "com.webos.app.hdmi2", "com.webos.app.home"];
const channels = ["switch.rack_a", "switch.rack_b", "switch.sofa_a", "switch.sofa_b"];
const devices = ["denon", "tv", "shield", "heos", "cast", "assistant"];
function check(ok) {
    if (!ok) throw Error("Invalid rehearsal or different outcome.");
}
function assertions(s) {
    const { denon, tv, shield, wiring } = s;
    check(inputs.includes(denon.input) && apps.includes(tv.appId));
    return {
        receiver: [denon.on, denon.input, denon.db, denon.mute, denon.codec === "DTS"],
        screen: [tv.power === "Active", apps.indexOf(tv.appId), wiring.picture],
        player: [shield.on, shield.app === "org.app"],
        playback: [
            s.heos.state === "play",
            s.heos.position,
            s.cast.state === "PLAYING",
            Math.round(s.cast.position * 1000),
        ],
        outlets: channels.map((id) => s.assistant[id] === "on"),
        links: devices.map((id) => {
            const f = s.faults[id];
            return [f.mode, f.moved, f.replacements, f.lose, channels.indexOf(f.stuck)];
        }),
        wifi: s.wifi,
        wiring: wiring.config,
        effects: wiring.history.filter((e) => e.source === "hdmi").map((e) => [e.target, e.value]),
    };
}

export function scriptLog(time, saved) {
    const rows = saved?.rows.slice() ?? [];
    let full = saved?.full ?? false;
    function add(...fields) {
        if (rows.length >= 512) full = true;
        else rows.push([time.now(), ...fields]);
    }
    function command(name, op, lost, avr, tv, outlets) {
        let value = null;
        if (name === "denon")
            value = {
                volume: avr.db,
                input: avr.input,
                power: avr.on,
                mute: avr.mute,
                mode: avr.mode,
                dynamicVolume: avr.dynamicVolume,
                setting: avr.compression ?? null,
            }[op];
        if (name === "tv" && op === "app") value = apps.indexOf(tv.appId);
        if (name === "assistant") value = outlets[op.split(" ")[0]] === "on";
        add("event", name, op, value, lost);
    }
    return {
        add,
        command,
        save: () => ({ rows, full }),
        export(state) {
            check(!full);
            return {
                fixture,
                seed: time.seed,
                ms: time.now(),
                actions: rows.slice(),
                assertions: assertions(state),
            };
        },
        apply([, , name, op, value], avr, tv, outlets, observe) {
            // Reproduce the observed effect at the peer, never issue a
            // command to the guest. No arbitrary property or address lookup.
            if (name === "denon") {
                if (op === "volume" && Number.isFinite(value) && value >= -80 && value <= 18) avr.db = value;
                else if (op === "input" && inputs.includes(value)) avr.input = value;
                else if (op === "power" && typeof value === "boolean") avr.on = value;
                else if (op === "mute" && typeof value === "boolean") avr.mute = value;
                else if (op === "mode" && ["Auto", "Stereo", "Direct", "Pure Direct"].includes(value))
                    avr.mode = value;
                else if (op === "dynamicVolume" && [0, 1, 2, 3].includes(value)) avr.dynamicVolume = value;
                else if (op === "setting" && [null, 0, 1, 2, 3, 4].includes(value)) avr.compression = value;
                else return false;
            } else if (name === "assistant") {
                const id = channels.find((channel) => op === channel + " on" || op === channel + " off");
                if (!id || typeof value !== "boolean") return false;
                outlets[id] = value ? "on" : "off";
            } else if (name === "tv" && op === "tv") tv.reportPower(false);
            else if (name === "tv" && op === "app" && [0, 1].includes(value)) tv.reportApp(apps[value]);
            else if ((name === "tv" || name === "shield") && (op === "key" || op === "edit")) {
                observe(name)(op);
                return true;
            } else return false;
            observe(name)("control", "puck", op);
            return true;
        },
    };
}

// There is no caller-supplied room, worker, flash path or network adapter.
// Regenerate the whole document to reject extra fields and stale assertions.
export async function replay(script) {
    check(
        script?.fixture === fixture &&
            Number.isSafeInteger(script.ms) &&
            script.ms >= 0 &&
            Number.isInteger(script.seed) &&
            script.seed >= 0 &&
            script.seed <= 0xffffffff &&
            Array.isArray(script.actions) &&
            script.actions.length <= 512,
    );
    const { equipment } = await import("./equipment.mjs");
    const timeline = rehearsal(() => {}, script.seed);
    const d = await equipment(timeline, () => {});
    try {
        for (const row of script.actions) {
            check(Array.isArray(row) && row.length <= 6);
            const [ms, kind, name, key, delay] = row;
            check(Number.isSafeInteger(ms) && ms >= timeline.now() && ms <= script.ms);
            timeline.elapsed(ms - timeline.now());
            if (kind === "press") check(d.press(name, key));
            else if (kind === "wire") check(d.configure(name, key));
            else if (kind === "fault") check(d.fault(name, key, delay));
            else check(kind === "event" && d.observation(row));
        }
        timeline.elapsed(script.ms - timeline.now());
        const result = d.script();
        check(isDeepStrictEqual(script, result));
        return result;
    } finally {
        timeline.close();
        await d.close();
    }
}
