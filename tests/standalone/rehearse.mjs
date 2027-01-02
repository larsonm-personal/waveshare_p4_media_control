import assert from "node:assert/strict";

// Replay only the three minimal cuts. Wait for observations, never an
// assumed network latency. The separate process timeout bounds a dead guest.
export async function rehearse(room, api, waitFor) {
    const { devices: d } = room;
    const snapshot = () => d.snapshot();
    const fault = (...args) => assert.ok(d.fault(...args));
    async function page(page) {
        const { dial } = await api("dial");
        if (dial.page === page) return dial;
        return (await api("input", { version: dial.version, page })).dial;
    }
    const read = async () => (await api("state")).readings;
    const waitInput = (name) => waitFor(name, async () => (await read()).denon?.input === name);
    // Use the same clock controls as the monitor. Even an accelerated
    // contact passes through GPIO and the guest's display input driver.
    async function advance(ms) {
        assert.ok(d.clock("pause"));
        await waitFor("paused", () => snapshot().timeline.paused);
        const start = snapshot().timeline.ms;
        assert.ok(d.mark(ms));
        await waitFor("marker", () => snapshot().timeline.paused);
        assert.ok(snapshot().timeline.ms - start >= ms);
        assert.ok(d.clock("normal"));
    }
    const { volumeLimit } = await api("state");
    await api("volume-limit", { previous: volumeLimit, db: -30 });
    d.press("denon", "player");
    await waitInput("MPLAY");
    const runs = [];
    let start, scenario;
    function begin(name) {
        scenario = name;
        start = snapshot();
    }
    try {
        for (let pass = 0; pass < 2; pass++) {
            const results = [];
            const initial = snapshot();
            let from = initial.commands.at(-1)?.sequence ?? 0;
            function finish(label, final) {
                const commands = snapshot().commands.filter((row) => row.sequence > from);
                from = commands.at(-1)?.sequence ?? from;
                const result = {
                    label,
                    commands: commands.map(({ name, action, lost }) => [name, action, lost]),
                    final,
                };
                console.log(JSON.stringify(result));
                results.push(result);
                return commands;
            }
            await page("home");
            const db = initial.denon.db;
            await waitFor("fresh level", async () => (await read()).denon?.db === db);
            begin("lost volume");
            fault("denon", "lose");
            room.input({ type: "turn", steps: -1 });
            await waitFor("lost volume readback", async () => (await read()).denon?.db === db - 0.5);
            const level = finish("lost volume", snapshot().denon.db);
            assert.equal(level.length, 1);
            assert.ok(level[0].lost && level[0].name === "denon" && level[0].action === "volume");
            d.press("denon", "louder");
            await waitFor("restored level", async () => (await read()).denon?.db === db);
            await page("keypad");
            await waitFor("Shield player", async () => (await api("state")).dial.castReady);
            // A complete tap on the unchanged route must reach Shield.
            begin("unchanged player");
            const touch = () => room.input({ type: "touch", x: 233, y: 233 });
            touch();
            room.input({ type: "release" });
            await waitFor("positive key control", () =>
                snapshot().commands.some((c) => c.sequence > from && c.name === "shield"),
            );
            const keys = finish("unchanged player", snapshot().denon.input);
            assert.equal(keys.length, 1);
            assert.equal(keys[0].action, "key");
            begin("changed player");
            touch();
            await advance(180);
            d.press("denon", "disc");
            await waitInput("BD");
            room.input({ type: "release" });
            await advance(600);
            assert.equal(finish("changed player", snapshot().denon.input).length, 0);
            d.press("denon", "player");
            await waitInput("MPLAY");
            if (snapshot().tv.power === "Active") d.press("tv", "power");
            await waitFor("protected outlet on", async () => {
                const r = await read();
                return r.tv?.on === false && r.home_assistant?.sub_a?.state === "on" && r.denon?.on;
            });
            begin("stuck outlet");
            fault("assistant", "switch.rack_a");
            const dial = await page("scenes");
            await api("input", { version: dial.version, gesture: "touch 233 233 233 233" });
            await advance(4000);
            await waitFor(
                "blocked shutdown",
                async () => (await api("state")).dial.scene?.state === "blocked",
            );
            const end = snapshot();
            const writes = finish("stuck outlet", [end.denon.on, end.assistant["switch.rack_a"]]);
            assert.ok(
                writes.length &&
                    writes.every((w) => w.name === "assistant" && w.action === "switch.rack_a off"),
            );
            assert.equal(writes.length, 3);
            assert.ok(end.denon.on && end.assistant["switch.rack_a"] === "on");
            fault("assistant", "unstick");
            d.press("tv", "power");
            await waitFor("TV active", async () => (await read()).tv?.on);
            runs.push(results);
        }
        assert.deepEqual(runs[0], runs[1]);
    } catch (error) {
        // Keep just the failing cut, including its initial routing and timing.
        // No setup prompts, HTTP payloads, tokens or TLS material.
        if (start) {
            const { timeline, commands } = snapshot();
            const skip = start.timeline.history.length + start.timeline.omitted - timeline.omitted;
            console.error(
                JSON.stringify({
                    scenario,
                    seed: timeline.seed,
                    at: start.timeline.ms,
                    denon: start.denon,
                    outlets: start.assistant,
                    app: start.tv.appId,
                    actions: timeline.history.slice(Math.max(0, skip)),
                    commands: commands.filter((row) => row.sequence > (start.commands.at(-1)?.sequence ?? 0)),
                }),
            );
        }
        throw error;
    }
    assert.ok(d.clock("pause"));
    await waitFor("pause", () => snapshot().timeline.paused);
    const before = snapshot().timeline.ms;
    fault("heos", "reboot");
    assert.ok(d.clock("step"));
    await waitFor("step", () => snapshot().timeline.paused);
    const elapsed = snapshot().timeline.ms - before;
    assert.ok(elapsed >= 2000 && elapsed < 2050 && snapshot().online.heos);
    assert.ok(d.clock("normal"));
    console.log("Two matching replays. Guest executed", elapsed, "ms through peer reboot.");
}
