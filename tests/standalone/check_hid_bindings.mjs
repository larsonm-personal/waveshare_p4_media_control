// Replacement, local edits and interrupted bond removal in the isolated P4.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { inputPanel } from "./hid_panel.mjs";

const [folder, image] = process.argv.slice(2);
const drive = new Map();
let room, panel;
async function boot() {
    const saved = room?.flash;
    if (room) await room.stop();
    room = await openRoom(folder, image, { saved, drive });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "boot");
    await room.api("login", { password });
    panel = inputPanel(room);
}

async function backup() {
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    const result = await room.api("configuration", { action: "open", section: "backup" });
    assert.ok(!/hid_input|hid_unbond|selected-input|remove-input/.test(JSON.stringify(result.data)));
    return result;
}

async function restore(old) {
    const { revision } = await backup();
    old.wheel.display.dark_after_seconds = 120;
    const request = "hidRestoreTest01";
    const review = await room.api("configuration", {
        action: "review",
        section: "restore",
        revision,
        draft: JSON.stringify(old),
        request,
    });
    assert.equal(review.state, "waiting");
    await panel.confirm();
    await room.advance(400);
    assert.equal((await room.api("configuration", { request, action: "status" })).state, "saved");
    await room.api("allow-pairing", { allow: false });
    await panel.page("home");
}

try {
    await boot();
    await panel.save(1, 1);
    const keyboard = await backup();
    await room.api("allow-pairing", { allow: false });
    await panel.save(2, 2, true);
    await restore(keyboard.data);
    await panel.attach(1, 85, 1, "rejected");
    await panel.attach(2, 44, 2);
    await panel.click(2, 0);
    await panel.click(2, 8, "next");
    await panel.click(2, 0, "release");
    console.log("Restoring a public keyboard-era backup preserved the private clicker.");

    await panel.open();
    await panel.tap(233, 183);
    await panel.tap(233, 243);
    await panel.confirm();
    const success = panel.title();
    await panel.done();
    await panel.page("home");
    await boot();
    await panel.attach(3, 44, 2);
    await panel.click(3, 0);
    await panel.click(3, 8, "previous");
    await panel.click(3, 0, "release");
    await panel.save(1, 1, true);
    await panel.attach(4, 44, 2, "rejected");
    await panel.attach(5, 85, 1);
    await panel.click(3, 8);
    console.log("The action edit survived restart. Replacement rejected the old clicker.");

    await panel.save(2, 2, true);
    await panel.attach(6, 44, 2);
    await panel.click(6, 0);
    await panel.click(6, 8, "next");
    const start = room.board.serial.length;
    await panel.send(10, 6, 44);
    await panel.forget();
    const pending = panel.title();
    assert.ok(!pending.equals(success), "Refused removal reported success");
    assert.equal(room.board.serial.slice(start).match(/HID trial release/g)?.length, 1);
    await panel.tap(150, 350);
    await panel.attach(7, 44, 2, "rejected");
    await panel.click(6, 8);
    await boot();
    await panel.attach(8, 44, 2, "rejected");
    await panel.open();
    assert.ok(pending.equals(panel.title()), "Missing removal retry after reboot");
    await panel.confirm();
    assert.ok(success.equals(panel.title()), "Retry did not finish");
    await panel.done();
    await panel.save(1, 1);
    await panel.attach(9, 85, 1);
    console.log(
        "Forget released once. Reboot retained the failed removal for retry without authorizing input.",
    );
    process.exit(0);
} catch (error) {
    console.error(error);
    process.exit(1);
}
