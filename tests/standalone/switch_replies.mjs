// A faulty switch can occupy any slot. Match on the saved roles so the
// test also works if the installer changes the order of the public plan.
import assert from "node:assert/strict";
import { inspect } from "./outage.mjs";

const outlets = { sub_a: "switch.first", sub_b: "switch.second", lamp: "light.lamp" };
const roles = Object.keys(outlets);
const state = (v, role) => v.readings.home_assistant?.[role]?.state;
const toggled = (value) => (value === "on" ? "off" : "on");

export async function checkSwitchReplies(room, ha, denon, tv) {
    const approvals = tv.log.approvals;
    const current = (v) => roles.every((r) => state(v, r) === ha.devices[outlets[r]]);
    await inspect(room, "initial states of three switches", current);

    async function fail(status, failed) {
        const id = outlets[failed] ?? "*";
        const fault = {
            id,
            status,
            body: status === 200 ? "<html>Maintenance</html>" : "{}",
            count: 0,
        };
        ha.control.failedRead = fault;
        await room.until(() => fault.count > 0, "first failed read " + status, 8000);
        for (const entity of Object.values(outlets)) ha.devices[entity] = toggled(ha.devices[entity]);
        denon.state.db -= 0.5;
        const denied = status === 401 || status === 403;
        if (status === 429) {
            const reads = ha.reads.length;
            await room.advance(1500);
            await room.api("refresh", {});
            await room.advance(4200);
            assert.equal(ha.reads.length, reads, "Refresh bypassed account rate limit");
            await room.advance(5300);
        } else await room.advance(denied || !failed ? 11000 : 4400);

        const during = await room.api("state");
        assert.equal(during.readings.denon.db, denon.state.db);
        assert.equal(during.readings.tv.model, "Test TV");
        assert.equal(during.readings.tv.buttons, true);
        if (denied) {
            assert.equal(fault.count, 1);
            assert.match(during.readings.home_assistant.error, /access.*Refresh/i);
            assert.ok(!during.readings.ir_ready);
        } else if (!failed) {
            assert.ok(fault.count >= 2 && fault.count <= 4, "a failed server received too many reads");
            assert.match(during.readings.home_assistant_notice, /retrying/i);
        } else {
            assert.ok(during.readings.home_assistant_notice);
            assert.ok(fault.count <= 2);
        }
        for (const role of roles) {
            if (!failed || denied || failed === role)
                assert.ok([undefined, "unavailable"].includes(state(during, role)), role + " stayed fresh");
            else assert.equal(state(during, role), ha.devices[outlets[role]], role + " was starved");
        }
        delete ha.control.failedRead;
        if (denied) {
            const reads = ha.reads.length;
            await room.advance(9000);
            assert.equal(ha.reads.length, reads, "authorization refusal should stay parked");
            await room.api("refresh", {});
        }
        const after = await inspect(room, "fresh switches after " + status, current, 18000);
        assert.ok(!after.readings.home_assistant_notice);
        assert.equal(tv.log.approvals, approvals);
        assert.deepEqual(denon.state.writes, []);
        assert.deepEqual(ha.writes, []);
        assert.deepEqual(tv.log.keys, []);
        console.log(
            "Home Assistant",
            status,
            failed ?? "all",
            "failed reads",
            fault.count,
            "fresh after recovery",
        );
    }

    for (const role of roles) await fail(503, role);
    for (const status of [404, 200, 429, 401, 403]) await fail(status, "sub_a");
    await fail(503);
    await fail(429);
    console.log("Home Assistant slot rotation, cooldown, authorization recovery and no writes passed.");
}
