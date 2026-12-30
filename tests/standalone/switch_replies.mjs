// Keep the HTTP server up. Only the first switch in each pass gets a
// failed response. The second switch and other two devices remain healthy.
import assert from "node:assert/strict";
import { inspect } from "./outage.mjs";

const state = (v, role) => v.readings.home_assistant?.[role]?.state;
const toggled = (value) => (value === "on" ? "off" : "on");

export async function checkSwitchReplies(room, ha, denon, tv) {
    const approvals = tv.log.approvals;
    const secondReads = () => ha.reads.filter((path) => path === "/api/states/switch.second").length;
    const current = (v) =>
        state(v, "sub_a") === ha.devices["switch.first"] && state(v, "sub_b") === ha.devices["switch.second"];
    await inspect(room, "initial states of both switches", current);

    for (const status of [429, 503, 404, 200, 401, 403]) {
        const fault = {
            id: "switch.first",
            status,
            body: status === 200 ? "<html>Maintenance</html>" : "{}",
            count: 0,
        };
        ha.control.failedRead = fault;
        await room.until(() => fault.count > 0, "first failed read " + status, 7500);
        const before = secondReads();
        ha.devices["switch.first"] = toggled(ha.devices["switch.first"]);
        ha.devices["switch.second"] = toggled(ha.devices["switch.second"]);
        denon.state.db -= 1;
        await room.advance(11000);

        const during = await room.api("state");
        const later = secondReads() - before;
        assert.equal(during.readings.denon.db, denon.state.db);
        assert.equal(during.readings.tv.model, "Test TV");
        assert.ok([undefined, "unavailable"].includes(state(during, "sub_a")));
        if (status === 404) {
            assert.ok(later > 0);
            assert.equal(state(during, "sub_b"), ha.devices["switch.second"]);
        }
        console.log("HA", status, "failed reads", fault.count, "healthy switch reads", later, during.readings.home_assistant);
        delete ha.control.failedRead;

        if (status === 401 || status === 403) {
            // Restoring access at the server does not notify the guest.
            // Observe any automatic recovery before asking for a fresh read.
            const reads = ha.reads.length;
            await room.advance(10500);
            console.log("HA after access restored", status, "automatic reads", ha.reads.length - reads);
            if (!current(await room.api("state"))) await room.api("refresh", {});
        }
        await inspect(room, "fresh switches after " + status, current);
        assert.equal(tv.log.approvals, approvals);
        assert.deepEqual(denon.state.writes, []);
        assert.deepEqual(ha.writes, []);
        assert.deepEqual(tv.log.keys, []);
    }
    console.log("Home Assistant replies checked. No device writes or new approvals.");
}
