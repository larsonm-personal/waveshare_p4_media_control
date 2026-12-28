// No board, shell or host folders. Exercise the same opaque byte interface the
// Windows host uses, including a commit that cannot reach protected storage.
import assert from "node:assert/strict";
import { serialize, deserialize } from "node:v8";
import { virtualDisk } from "../../desktop/firmware/host/usb.mjs";
import { usbCapacity } from "../../desktop/firmware/emulator/storage.mjs";

let snapshot,
    fail = false;
const flash = {
    load: () => (snapshot ? deserialize(snapshot) : undefined),
    save(data) {
        if (fail) throw Error("Disk full");
        snapshot = serialize(data);
    },
};
const disk = virtualDisk(flash);
const file = "room.jsonc";
const original = Buffer.from("// Original\n{}");
const changed = Buffer.from("// New\n{}");
const fill = (bytes) => new Map([[file, bytes]]);
const read = () => disk.edit({ action: "read" });
const write = (version, files) => disk.edit({ action: "write", version, files });
const draft = [[file, changed.toString("base64")]];
assert.equal(disk.write(fill(original)), true);
disk.save({ nvs: Buffer.from("private"), remotes: Buffer.from("installed") });
const old = read();
assert.deepEqual(old.files, [[file, original.toString("base64")]]);
assert.equal(disk.write(fill(Buffer.alloc(usbCapacity))), false);
assert.equal(disk.write(new Map([["../invalid", original]])), false);
assert.ok(write(old.version, [...draft, ...draft]).error);
assert.ok(write(old.version, [[file, "invalid"]]).error);
assert.ok(write(old.version, [["remotes/../face.svg", ""]]).error);
for (const [part, limit] of [
    ["profile.jsonc", 64],
    ["face.svg", 128],
]) {
    const data = Buffer.alloc(limit * 1024 + 1).toString("base64");
    assert.match(write(old.version, [["remotes/demo/" + part, data]]).error, /exceeds/);
}
assert.deepEqual(read(), old);
fail = true;
assert.ok(write(old.version, draft).error);
assert.deepEqual(read(), old);
fail = false;
assert.ok(disk.write(fill(Buffer.from("// Firmware\n{}"))));
assert.ok(write(old.version, draft).error);
assert.ok(write(read().version, draft).saved);
assert.equal(disk.write(fill(original)), false);
const rebooted = virtualDisk(flash);
assert.deepEqual(rebooted.edit({ action: "read" }).files, draft);
assert.ok(rebooted.saved.nvs.equals(Buffer.from("private")));
assert.ok(rebooted.saved.remotes.equals(Buffer.from("installed")));
assert.throws(() => virtualDisk({ load: () => ({ drive: "damaged" }) }), /USB medium/);
const drawing = "remotes/sample/face.svg";
assert.ok(rebooted.write(new Map([[drawing, original]])));
rebooted.repairs.add("sample");
const current = rebooted.edit({ action: "read" });
const restore = { action: "restore", version: current.version, id: "sample" };
assert.ok(rebooted.edit({ ...restore, files: draft }).error);
assert.deepEqual(rebooted.edit(restore), { restore: "sample" });
assert.ok(rebooted.edit(restore).error);
const repairing = virtualDisk(flash, "sample");
assert.ok(!repairing.drive.has(drawing));
fail = true;
assert.equal(repairing.write(new Map([[drawing, changed]])), false);
assert.ok(virtualDisk(flash).drive.get(drawing).equals(original));
console.log("USB snapshot tests passed, including a stale editor, failed repair and a late firmware write.");
