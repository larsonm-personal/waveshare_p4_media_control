/* exported dialFeed */
"use strict";

// One in-flight GET, one newest revision. A POST receipt is never a picture.
// Only the browser holds a validator. A response from an old login or a
// canceled read cannot rearm the timer or repaint a later selection.
function dialFeed(read, show, unavailable, clock = () => performance.now()) {
    let active = false,
        timer,
        running,
        tag,
        last = 0,
        accepted = 0,
        fastUntil = 0,
        immediate = false;

    function schedule(ms) {
        clearTimeout(timer);
        if (active) timer = setTimeout(poll, Math.max(0, ms));
    }

    function remember(data) {
        const order = data.dial.serial;
        if (order < last || order < accepted) return false;
        if (order > last) fastUntil = clock() + 1200;
        last = order;
        tag = data.viewTag;
        return true;
    }

    async function poll() {
        if (!active || running) return;
        const job = new AbortController();
        running = job;
        const start = clock();
        immediate = false;
        let failed = false;
        try {
            const data = await read(tag, job.signal);
            if (running !== job || !active || !data) return;
            if (data.dial.serial > last && data.dial.serial >= accepted) {
                show(data);
                remember(data);
            } else if (data.dial.serial === last) tag = data.viewTag;
        } catch (error) {
            if (running === job && active) {
                failed = true;
                tag = undefined;
                unavailable(error);
            }
        } finally {
            if (running === job) {
                running = undefined;
                // The tab is visible. A local touch can end a long idle
                // period without a POST here to prompt an immediate read.
                const interval = clock() < fastUntil ? 80 : 240;
                // Pace starts. A slow reader skips intermediate versions.
                schedule(failed ? 1500 : immediate || last < accepted ? 0 : start + interval - clock());
            }
        }
    }
    return {
        full(data) {
            if (!data.dial || !remember(data)) return false;
            if (!active) {
                active = true;
                schedule(80);
            }
            return true;
        },
        receipt(serial) {
            if (!active) return;
            accepted = Math.max(serial, accepted);
            fastUntil = clock() + 1200;
            if (running) immediate = true;
            else schedule(0);
        },
        stop() {
            active = immediate = false;
            clearTimeout(timer);
            running?.abort();
            running = tag = undefined;
            last = accepted = fastUntil = 0;
        },
    };
}
