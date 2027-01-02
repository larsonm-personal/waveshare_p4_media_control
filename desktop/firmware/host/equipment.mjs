// All device state lives outside the guest, including across puck reboots.
// The only guest-facing interface is the registered loopback endpoint list.
import { wiring } from "./wiring.mjs";
import { controls } from "./controls.mjs";
import { randomBytes } from "node:crypto";
import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { receiver } from "../../../tests/standalone/receiver.mjs";
import { assistant } from "../../../tests/standalone/assistant.mjs";
import { television } from "../../../tests/standalone/tv.mjs";
import { shield } from "../../../tests/standalone/shield.mjs";
import { castReceiver } from "../../../tests/standalone/cast.mjs";
import { player } from "../../../tests/standalone/heos.mjs";
import { scriptLog } from "./script.mjs";
import { interruption } from "./interruption.mjs";

function identities() {
    const shell = join(process.env.SystemRoot, "System32/WindowsPowerShell/v1.0/powershell.exe");
    const script = fileURLToPath(new URL("./identities.ps1", import.meta.url));
    try {
        const data = execFileSync(
            shell,
            ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", script],
            { windowsHide: true, encoding: "ascii", timeout: 20000, stdio: ["ignore", "pipe", "pipe"] },
        );
        return data
            .trim()
            .split(/\s+/)
            .map((line) => ({ pfx: Buffer.from(line, "base64") }));
    } catch {
        // Child process errors may include captured stdout.
        throw Error("Could not create temporary virtual room identities.");
    }
}

export async function equipment(timeline, disconnect, saved) {
    const keys = saved?.keys ?? identities();
    const [screen, android, media, tvSpare, shieldSpare, castSpare] = keys;
    let credential = saved?.credential ?? randomBytes(18).toString("hex");
    let tvKey = saved?.tvKey ?? randomBytes(12).toString("hex");
    const story = scriptLog(timeline, saved?.story);
    const services = new Map();
    const events = [];
    const wifi = new Uint8Array(new SharedArrayBuffer(1));
    Atomics.store(wifi, 0, 1);
    const commands = [];
    let recordCommand,
        sequence = 0,
        panel,
        cable;
    // Handlers supply fixed operation names only. Never keep request bodies,
    // URLs, raw frames, pairing codes, cookies, TLS keys or auth headers.
    const observe =
        (name) =>
        (action, source = "puck", intent) => {
            events.push({ sequence: ++sequence, name, action, source });
            if (events.length > 96) events.shift();
            if (source !== "puck" || !["control", "key", "edit"].includes(action)) return false;
            if (action === "control") cable?.changed("puck", intent);
            const service = services.get(name);
            const lost = service.lose && action === "control";
            recordCommand(name, intent ?? action, lost);
            timeline.record(name, "puck", intent ?? action);
            commands.push({ sequence, ms: timeline.now(), name, action: intent ?? action, lost });
            if (commands.length > 96) commands.shift();
            if (lost) {
                service.lose = false;
                timeline.record(name, "reply lost", intent);
            }
            return lost;
        };
    async function own(name, peer) {
        const endpoints = name === "shield" ? [peer.pairing, peer.remote] : [peer];
        const active = new Uint8Array(new SharedArrayBuffer(1));
        const service = { active, wifi, endpoints, gates: [], mode: "normal", lose: false, replacements: 0 };
        services.set(name, service);
        for (const endpoint of endpoints) {
            const gate = await interruption(endpoint.target, timeline, service, name);
            service.gates.push(gate);
            endpoint.target = gate.target;
        }
        Atomics.store(active, 0, 1);
        return peer;
    }
    function cut(service) {
        for (const gate of service.gates) gate.cut();
    }
    function setOnline(name, online) {
        const service = services.get(name);
        if (!service || typeof online !== "boolean") throw Error("Invalid equipment selection.");
        service.cancel?.();
        service.cancel = undefined;
        service.mode = online ? "normal" : "offline";
        Atomics.store(service.active, 0, Number(online));
        cut(service);
    }
    async function close() {
        cable?.close();
        panel?.close();
        for (const service of services.values()) {
            Atomics.store(service.active, 0, 0);
            for (const gate of service.gates) gate.close();
            for (const { server } of service.endpoints) server.close();
        }
    }
    try {
        const denon = await own("denon", await receiver(observe("denon")));
        denon.state.input = "MPLAY";
        const music = { state: "pause", position: 500 };
        const heos = await own("heos", await player("192.0.2.10", music, observe("heos")));
        const tv = await own(
            "tv",
            await television(screen, "192.0.2.20", {
                key: tvKey,
                manual: true,
                observe: observe("tv"),
            }),
        );
        const remote = await own(
            "shield",
            await shield(android, { observe: observe("shield"), approved: saved?.approved }),
        );
        const cast = await own("cast", await castReceiver(media, observe("cast")));
        const channels = {
            "switch.rack_a": "off",
            "switch.rack_b": "on",
            "switch.sofa_a": "off",
            "switch.sofa_b": "off",
        };
        const ha = await own(
            "assistant",
            await assistant(null, { credential, channels, observe: observe("assistant") }),
        );
        if (saved) {
            const s = saved.state;
            Object.assign(denon.state, s.denon, {
                compression: saved.compression,
                model: saved.model,
                mode: saved.mode ?? "Stereo",
                dynamicVolume: saved.dynamicVolume ?? 1,
            });
            Object.assign(channels, s.assistant);
            Object.assign(music, s.heos);
            Object.assign(cast.control, s.cast, { session: saved.castSession });
            tv.reportPower(s.tv.power === "Active");
            tv.reportApp(s.tv.appId);
            remote.reportPower(s.shield.on);
            remote.state.original = s.shield.app === "org.app";
            remote.changeApp(remote.state.original);
        }
        recordCommand = (name, intent, lost) =>
            story.command(name, intent, lost, denon.state, tv.state, channels);
        panel = controls({ denon, tv, remote, cast, heos, music, channels }, timeline.now);
        cable = wiring(
            { denon, tv, remote, channels },
            (target, value) => {
                const name = target === "input" ? "denon" : target === "app" ? "tv" : target;
                observe(name)(String(value), "hdmi");
            },
            timeline.now,
            saved?.state.wiring,
        );
        const peers = [
            {
                name: "receiver.test",
                ip: "192.0.2.10",
                service: "denon",
                ports: [
                    [8080, denon.target],
                    [1255, heos.target],
                ],
            },
            { name: "assistant.test", ip: "192.0.2.12", service: "assistant", ports: [[8123, ha.target]] },
            {
                name: "shield.test",
                ip: "192.0.2.15",
                service: "shield",
                ports: [
                    [6466, remote.remote.target],
                    [6467, remote.pairing.target],
                    [8009, cast.target],
                ],
            },
            { name: "television.test", ip: "192.0.2.20", service: "tv", ports: [[3001, tv.target]] },
        ];
        for (const [i, peer] of peers.entries()) {
            peer.moved = new Uint8Array(new SharedArrayBuffer(1));
            peer.alternate = "192.0.2." + (110 + i);
        }
        const boxes = new Map(
            [...services.keys()].map((name) => [
                name,
                peers.find((peer) =>
                    peer.ports.some(([, target]) => target.active === services.get(name).active),
                ),
            ]),
        );
        function replace(name, service) {
            service.replacements++;
            if (name === "denon") denon.state.model = "AVR-X" + (4000 + service.replacements) + "H";
            if (name === "heos") music.pid = -21 - service.replacements;
            if (name === "assistant") ha.control.expected = credential = randomBytes(18).toString("hex");
            if (name === "tv") {
                tvKey = randomBytes(12).toString("hex");
                tv.replaceKey(tvKey);
            }
            if (name === "shield") remote.forget();
            if (name === "cast") cast.control.session = "replacement-" + service.replacements;
            setIdentity(name, service);
        }
        function setIdentity(name, service) {
            if (["tv", "shield", "cast"].includes(name)) {
                const identity =
                    service.replacements % 2
                        ? { tv: tvSpare, shield: shieldSpare, cast: castSpare }[name]
                        : { tv: screen, shield: android, cast: media }[name];
                for (const { server } of service.endpoints) server.setSecureContext(identity);
            }
        }
        function fault(name, key) {
            if (name === "network") {
                if (!["join", "leave"].includes(key)) return false;
                Atomics.store(wifi, 0, Number(key === "join"));
                if (key === "leave") {
                    disconnect();
                    for (const service of services.values()) cut(service);
                }
                return true;
            }
            const service = services.get(name);
            if (!service) return false;
            if (key === "move") {
                const box = boxes.get(name);
                const moved = Atomics.xor(box.moved, 0, 1) === 0;
                const address = moved ? box.alternate : box.ip;
                if (box.service === "denon") music.ip = address;
                if (box.service === "tv") tv.move(address);
                for (const [id, peer] of boxes) if (peer === box) cut(services.get(id));
            } else if (["lose", "disarm"].includes(key) && ["denon", "assistant"].includes(name)) {
                service.lose = key === "lose";
            } else if (name === "assistant" && (key === "unstick" || Object.hasOwn(channels, key))) {
                ha.control.stuck = key === "unstick" ? undefined : key;
            } else if (key === "disconnect") cut(service);
            else if (["reboot", "replace", "offline"].includes(key)) {
                setOnline(name, false);
                if (key === "replace") replace(name, service);
                if (key !== "offline") {
                    service.mode = "reboot";
                    service.cancel = timeline.after(2000, name + " online", () => {
                        setOnline(name, true);
                        timeline.record(name, "online");
                    });
                }
            } else if (["normal", "slow", "silent"].includes(key)) {
                if (!Atomics.load(service.active, 0) || service.mode === "silent") setOnline(name, true);
                service.mode = key;
                service.delay = 500 + (((timeline.seed ^ name.charCodeAt(0)) >>> 0) % 101);
            } else return false;
            return true;
        }
        function state() {
            const { input, db, mute, on } = denon.state;
            const { state, position, duration } = cast.control;
            return {
                wiring: cable.snapshot(),
                online: Object.fromEntries(
                    [...services].map(([name, service]) => [name, Boolean(Atomics.load(service.active, 0))]),
                ),
                wifi: Boolean(Atomics.load(wifi, 0)),
                faults: Object.fromEntries(
                    [...services].map(([name, s]) => [
                        name,
                        {
                            mode: s.mode,
                            lose: s.lose,
                            replacements: s.replacements,
                            moved: Boolean(Atomics.load(boxes.get(name).moved, 0)),
                            address: Atomics.load(boxes.get(name).moved, 0)
                                ? boxes.get(name).alternate
                                : boxes.get(name).ip,
                            stuck: name === "assistant" ? ha.control.stuck : undefined,
                        },
                    ]),
                ),
                denon: { input, db, mute, on, codec: denon.state.codec ?? "PCM" },
                heos: { ...music },
                tv: { ...tv.state, pending: tv.pending },
                shield: {
                    on: remote.state.on,
                    paired: remote.paired,
                    app: remote.state.app,
                    sessions: remote.state.sessions,
                },
                cast: { state, position, duration },
                assistant: { ...channels },
            };
        }
        if (saved) {
            const s = saved.state;
            for (const [name, service] of services) {
                const current = s.faults[name];
                service.replacements = current.replacements;
                setIdentity(name, service);
                if (current.moved && !Atomics.load(boxes.get(name).moved, 0)) fault(name, "move");
                if (!["normal", "slow", "silent", "offline"].includes(current.mode))
                    throw Error("Unsettled device.");
                fault(name, current.mode);
                service.lose = current.lose;
                if (current.stuck) fault(name, current.stuck);
            }
            Atomics.store(wifi, 0, Number(s.wifi));
        }
        let scheduled = 0;
        // Keep the paired remote alive on room time. The interruption
        // gate can still suppress these frames to simulate a silent peer.
        let nextPing = timeline.now() + 10000;
        timeline.start(
            state(),
            () => {
                if (timeline.now() >= nextPing) {
                    remote.heartbeat();
                    nextPing = timeline.now() + 10000;
                }
                panel.advance();
                cable.advance();
            },
            cable.next,
        );
        return {
            peers,
            wifi,
            close,
            setOnline(name, online) {
                setOnline(name, online);
                story.add("fault", name, online ? "normal" : "offline", 0);
            },
            checkpoint() {
                if (tv.pending || remote.code || timeline.snapshot().next) throw Error("Room busy.");
                panel.settle();
                return {
                    keys,
                    credential,
                    tvKey,
                    approved: remote.approval,
                    model: denon.state.model,
                    compression: denon.state.compression,
                    mode: denon.state.mode,
                    dynamicVolume: denon.state.dynamicVolume,
                    castSession: cast.control.session,
                    state: state(),
                    story: story.save(),
                };
            },
            script() {
                if (timeline.snapshot().next) throw Error("Room busy.");
                panel.settle();
                return story.export(state());
            },
            // Used only by the detached script verifier. This method is
            // deliberately absent from the monitor's command dispatcher.
            observation(row) {
                return story.apply(row, denon.state, tv, channels, observe);
            },
            snapshot() {
                return {
                    ...state(),
                    events: events.map((e) => ({ ...e })),
                    commands: commands.slice(),
                    timeline: timeline.snapshot(),
                };
            },
            configure(key, value) {
                if (!cable.configure(key, value)) return false;
                story.add("wire", key, value);
                timeline.record("wiring", key, value);
                return true;
            },
            clock: timeline.clock,
            mark: timeline.mark,
            fault(name, key, delay = 0) {
                if (!Number.isInteger(delay) || delay < 0 || delay > 10000 || typeof key !== "string")
                    return false;
                if (delay) {
                    if (
                        !services.has(name) ||
                        !["normal", "slow", "silent", "disconnect", "offline", "reboot"].includes(key) ||
                        scheduled >= 16
                    )
                        return false;
                    story.add("fault", name, key, delay);
                    scheduled++;
                    timeline.after(delay, name + " " + key, () => {
                        scheduled--;
                        fault(name, key);
                        timeline.record(name, key);
                    });
                    timeline.record(name, "schedule " + key, delay);
                    return true;
                }
                if (!fault(name, key)) return false;
                story.add("fault", name, key, 0);
                timeline.record(name, key);
                return true;
            },
            press(name, key) {
                if (!panel.press(name, key)) return false;
                story.add("press", name, key);
                timeline.record(name, key);
                observe(name)(key, "remote");
                const selecting =
                    name === "denon" && ["disc", "player", "phone", "returnAudio", "cable"].includes(key);
                cable.changed(
                    "remote",
                    selecting ? "input" : name === "tv" && key !== "power" ? "app" : undefined,
                );
                return true;
            },
            // Keep these out of replayable status frames. Only a local
            // operator requesting setup data should receive a secret.
            setup(action, prompt) {
                if (
                    tv.pending &&
                    prompt === tv.log.approvals &&
                    (action === "approve" || action === "decline")
                ) {
                    timeline.record("tv", action);
                    tv.respond(action === "approve");
                }
                if (action === "token") return { token: credential };
                return { pending: tv.pending ? tv.log.approvals : null, code: remote.code };
            },
        };
    } catch (error) {
        await close();
        throw error;
    }
}
