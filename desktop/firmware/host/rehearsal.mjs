// The P4 grants elapsed time only after executing it. The worker waits at a
// batch boundary until the host dispatches all events through that boundary.
export function rehearsal(send, seed = 0x504c4159, saved) {
    let now = saved?.ms ?? 0,
        mode = "normal",
        waiting = false,
        boundaryReady,
        watchdog,
        warning = "",
        initial;
    const queue = [],
        history = saved?.history.slice() ?? [];
    let omitted = saved?.omitted ?? 0,
        tick,
        due;
    function record(device, action, value) {
        if (history.length === 128) {
            history.shift();
            omitted++;
        }
        history.push({ ms: now, device, action, value });
    }
    function after(delay, label, fire) {
        const event = { at: now + delay, label, fire };
        queue.push(event);
        queue.sort((a, b) => a.at - b.at);
        return () => {
            const i = queue.indexOf(event);
            if (i >= 0) queue.splice(i, 1);
        };
    }
    function next() {
        const at = due?.() ?? Infinity;
        const first = queue[0];
        if (Number.isFinite(at) && (!first || at < first.at)) return { at, label: "HDMI" };
        if (first) return { at: first.at, label: first.label };
        return null;
    }
    function pause() {
        mode = "paused";
        clearTimeout(watchdog);
    }
    function pump() {
        if (!waiting || mode === "paused") return;
        const event = next();
        if (mode === "step" && !event) {
            pause();
            return;
        }
        waiting = false;
        send({
            type: "slice",
            fast: mode === "step",
            ms: Math.min(25, event ? Math.max(1, event.at - now) : 25),
        });
    }
    function clock(key) {
        warning = "";
        if (key === "pause") pause();
        else if (key === "normal") {
            pause();
            mode = "normal";
        } else if (key === "step" && next() && mode !== "step") {
            mode = "step";
            watchdog = setTimeout(() => {
                pause();
                warning = "Step exceeded 30 real seconds. Inspect the board or resume.";
            }, 30000);
            watchdog.unref();
        } else return false;
        record("clock", key);
        pump();
        return true;
    }
    function mark(ms) {
        if (mode !== "paused" || !waiting || !Number.isInteger(ms) || ms < 1 || ms > 10000 || next())
            return false;
        record("clock", "advance", ms);
        after(ms, "marker", () => record("clock", "marker"));
        return clock("step");
    }
    function elapsed(ms) {
        const end = now + ms;
        const stop = next()?.at;
        while (queue.length && queue[0].at <= end) {
            const event = queue.shift();
            now = event.at;
            tick();
            event.fire();
        }
        now = end;
        tick();
        if (mode === "step" && stop <= now) pause();
        waiting = true;
        boundaryReady?.resolve();
        pump();
    }
    async function boundary(action) {
        if (mode === "step" || next()) throw Error("Pending events.");
        const resume = mode === "normal";
        pause();
        let timer;
        try {
            if (!waiting) {
                boundaryReady = Promise.withResolvers();
                timer = setTimeout(() => boundaryReady.reject(Error("Board did not pause.")), 5000);
                await boundaryReady.promise;
            }
            return await action();
        } finally {
            clearTimeout(timer);
            boundaryReady = undefined;
            if (resume) {
                mode = "normal";
                pump();
            }
        }
    }
    function restart() {
        waiting = false;
        pause();
        mode = "normal";
        warning = "";
    }
    return {
        seed,
        now: () => now,
        record,
        after,
        clock,
        mark,
        elapsed,
        restart,
        boundary,
        start(state, update, deadline) {
            initial = saved?.initial ?? structuredClone(state);
            tick = update;
            due = deadline;
        },
        snapshot() {
            return {
                ms: now,
                mode,
                paused: waiting && mode === "paused",
                next: next(),
                warning,
                seed,
                initial,
                omitted,
                history: history.slice(),
            };
        },
        close() {
            pause();
            queue.length = 0;
        },
    };
}
