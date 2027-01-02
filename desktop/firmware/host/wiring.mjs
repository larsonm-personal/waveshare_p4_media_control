// Anonymous signal chains, not scene definitions. Ports are physical TV
// jacks. Each receiver input or direct TV jack has one upstream player.
const fixtures = {
    receiver: { port: 1, inputs: { BD: "Disc", MPLAY: "Shield" }, direct: "Roku", arc: "eARC" },
    direct: { port: 2, inputs: { BD: "Disc", "SAT/CBL": "Roku" }, direct: "Shield", arc: "ARC" },
};
const hdmi = (port) => "com.webos.app.hdmi" + port;
const defaults = {
    layout: "receiver",
    arc: "eARC",
    discOutlet: "none",
    tvToDenon: false,
    denonToTv: false,
    linkToShield: false,
    shieldToLink: false,
    followReceiver: false,
    followTV: false,
    picture: "immediate",
};
const choices = {
    layout: Object.keys(fixtures),
    arc: ["none", "ARC", "eARC"],
    discOutlet: ["none", "switch.rack_a", "switch.rack_b", "switch.sofa_a", "switch.sofa_b"],
    picture: ["immediate", "delayed", "absent"],
};

function signal(state, config) {
    const { port, inputs, direct } = fixtures[config.layout];
    const jack = "HDMI " + port;
    const receiver = "Denon " + state.input;
    const player = inputs[state.input];
    const absent = (name) => (name === "Shield" && !state.shield) || (name === "Disc" && !state.disc);
    const viaReceiver = state.app === hdmi(port);
    const viaDirect = state.app === hdmi(3 - port);
    let reason = "",
        video = [],
        audio = [];
    if (!state.tv) reason = "TV off";
    else if (viaReceiver) {
        video = [player ?? "No video source", receiver, jack, "TV"];
        if (!state.denon) reason = "Receiver off";
        else if (!player) reason = "No video source";
        else if (absent(player)) reason = player + " off";
    } else if (viaDirect) {
        video = [direct, "HDMI " + (3 - port), "TV"];
        if (absent(direct)) reason = direct + " off";
    } else video = ["TV app", "TV"];
    if (state.denon) {
        if (state.input === "BT") audio = ["Phone", "Bluetooth", receiver];
        else if (player && !absent(player)) audio = [player, receiver];
        else if (state.input === "TV" && config.arc !== "none" && state.tv && !viaReceiver && !reason)
            audio = ["TV", jack + " " + config.arc, receiver];
    }
    return { video, audio, reason, hdmi: state.tv && (viaReceiver || viaDirect) };
}

// Inject a monotonic clock so the same effects can be stepped without sleeps.
// There is one queued event per destination, at most three power changes,
// two selectors and one picture. Later choices supersede pending selectors.
export function wiring({ denon, tv, remote, channels }, emit, clock, restored) {
    const now = clock ?? (() => Math.floor(performance.now()));
    const config = { ...defaults, ...restored?.config };
    const pending = new Map();
    const history = [];
    const started = restored ? 0 : now();
    let cause = 0,
        visible = true,
        pictureKey,
        timer;
    // No periodic wakeups in an idle room. A test clock is stepped explicitly.
    function schedule() {
        if (clock) return;
        clearTimeout(timer);
        if (!pending.size) return;
        timer = setTimeout(advance, Math.max(0, next() - now()));
        timer.unref();
    }
    function read() {
        return {
            tv: tv.state.power === "Active",
            denon: denon.state.on,
            shield: remote.state.on,
            input: denon.state.input,
            app: tv.state.appId,
            disc: config.discOutlet === "none" || channels[config.discOutlet] === "on",
        };
    }
    let state = read();
    function record(time, id, source, target, value) {
        history.push({ ms: time - started, id, source, target, value });
        if (history.length > 32) history.shift();
    }
    function updatePicture(time, id) {
        const { video, reason, hdmi: external } = signal(state, config);
        // A change to an unrelated outlet or audio link cannot restart sync.
        const key = JSON.stringify([video, reason, config.picture]);
        if (pictureKey === key) return;
        pictureKey = key;
        pending.delete("picture");
        visible = !reason && (!external || config.picture === "immediate");
        if (external && !reason && config.picture === "delayed")
            pending.set("picture", { at: time + 2000, id });
    }
    updatePicture(started, 0);
    if (restored) {
        // Saves are made only after all HDMI effects have settled.
        pending.clear();
        visible = restored.picture === "Picture";
        history.push(...restored.history);
        cause = history.at(-1)?.id ?? 0;
    }
    function powerLinks() {
        const link = config.layout === "receiver" ? "denon" : "tv";
        return [
            ["tv", "denon", config.tvToDenon],
            ["denon", "tv", config.denonToTv],
            [link, "shield", config.linkToShield],
            ["shield", link, config.shieldToLink],
        ];
    }
    function propagate(target, time, id, visited) {
        visited.add(target);
        for (const [from, to, enabled] of powerLinks()) {
            if (!enabled || from !== target || visited.has(to)) continue;
            visited.add(to);
            pending.delete(to);
            if (state[to] !== state[from])
                pending.set(to, { at: time + 200, id, value: state[from], visited });
        }
    }
    function cancelSelectors() {
        pending.delete("app");
        pending.delete("input");
    }
    function follow(target, time, id) {
        if (!state.tv || !state.denon) return;
        const { port, inputs } = fixtures[config.layout];
        if (target === "input" && config.followReceiver && inputs[state.input] && state.app !== hdmi(port))
            pending.set("app", { at: time + 200, id, value: hdmi(port) });
        if (
            target === "app" &&
            config.followTV &&
            config.arc !== "none" &&
            state.app !== hdmi(port) &&
            state.input !== "TV"
        )
            pending.set("input", { at: time + 200, id, value: "TV" });
    }
    // Observe a completed peer mutation. Never feed generated changes back
    // through this entry point as new commands.
    function changed(source, intent) {
        const time = now();
        const previous = state;
        state = read();
        const keys = Object.keys(state).filter((key) => state[key] !== previous[key]);
        if (intent === "app" || intent === "input") cancelSelectors();
        if (!keys.length) {
            schedule();
            return;
        }
        const id = ++cause;
        for (const key of keys) {
            record(time, id, source, key, state[key]);
            if (key === "disc") continue;
            cancelSelectors();
            if (key === "input" || key === "app") follow(key, time, id);
            else {
                // A later explicit power change owns the whole new cascade.
                for (const key of ["tv", "denon", "shield"]) pending.delete(key);
                propagate(key, time, id, new Set());
            }
        }
        updatePicture(time, id);
        schedule();
    }
    function advance() {
        const time = now();
        for (let step = 0; step < 8; step++) {
            let next;
            for (const [target, event] of pending) {
                if (event.at <= time && (!next || event.at < next.at)) next = { target, ...event };
            }
            if (!next) break;
            const { target, at, id, value, visited } = next;
            pending.delete(target);
            if (target === "picture") {
                visible = true;
                record(at, id, "hdmi", target, "stable");
                continue;
            }
            if (target === "tv") tv.reportPower(value);
            if (target === "denon") denon.state.on = value;
            if (target === "shield") remote.reportPower(value);
            if (target === "app") tv.reportApp(value);
            if (target === "input") denon.state.input = value;
            state = read();
            record(at, id, "hdmi", target, value);
            emit(target, value);
            if (visited) propagate(target, at, id, visited);
            updatePicture(at, id);
        }
        schedule();
    }
    function configure(key, value) {
        if (typeof key !== "string" || !Object.hasOwn(defaults, key)) return false;
        if (Object.hasOwn(choices, key) ? !choices[key].includes(value) : typeof value !== "boolean")
            return false;
        if (config[key] === value) return true;
        config[key] = value;
        if (key === "layout") {
            config.arc = fixtures[value].arc;
            pictureKey = undefined;
            pending.clear();
        } else if (key === "arc" || key === "followTV" || key === "followReceiver") {
            if (key === "followReceiver") pending.delete("app");
            else pending.delete("input");
        } else if (typeof value === "boolean" && !value) {
            for (const name of ["tv", "denon", "shield"]) pending.delete(name);
        }
        state = read();
        const id = ++cause;
        record(now(), id, "setup", key, value);
        updatePicture(now(), id);
        schedule();
        return true;
    }
    function snapshot() {
        const { video, audio, reason } = signal(state, config);
        const picture = reason || (visible ? "Picture" : pending.has("picture") ? "Syncing" : "No picture");
        return {
            config: { ...config },
            video,
            audio,
            picture,
            pending: pending.size,
            history: history.map((event) => ({ ...event })),
        };
    }
    function close() {
        clearTimeout(timer);
        pending.clear();
    }
    function next() {
        return Math.min(...Array.from(pending.values(), (event) => event.at));
    }
    return { changed, configure, advance, snapshot, close, next };
}
