import { flashLayout } from "../../emulator/recovery.mjs";
// Confirm on the local dial. Interrupt the reset on either side of its NVS commit.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { sendFile } from "../../emulator/ota_host.mjs";
import { openDriveBoard } from "./drive_board.mjs";

const { chip, board, wait, tap, scrollToEnd, command, see, selectDrive, readHandsets } = await openDriveBoard(
    process.argv.slice(2),
);
board.allowRestart = true;
const sample = (name) => readFileSync(new URL(name, import.meta.url), "utf8");
const data = (name) => sample("../../../../modules/image_remote/profiles/" + name);
const flash = () => Buffer.from(chip.flash_state());
const bank = (bytes, n) =>
    bytes.subarray(flashLayout.remotes + n * 0x20000, flashLayout.remotes + 0x20000 + n * 0x20000);
const document = (name) =>
    JSON.parse(board.serial.match(new RegExp("^OTA doc " + name + "\\.jsonc rw (.+)$", "m"))[1]);
const json = (text) => JSON.parse(text.replace(/^\/\/.*$/gm, ""));

function apply(files, action = "docs") {
    sendFile(chip, Buffer.from(JSON.stringify(files)), "normal", action);
    see(/OTA state copied/);
    command("eject");
    see(action === "edit" ? /OTA state wifiReview/ : /OTA state wheelReview/);
    wait(160);
    tap(313, 347);
    see(/OTA state menu/);
}

function openReset() {
    see(/OTA state menu/);
    wait(180);
    tap(233, 380); // Open dial
    see(/OTA state room/);
    tap(233, 411); // Scenes
    tap(233, 411); // Settings
    scrollToEnd();
    tap(233, 323);
}

try {
    selectDrive();
    apply(json(sample("../../../../wifi.example.json")), "edit");
    see(/OTA WiFi saved/);
    selectDrive();
    const original = document("room");
    const stock = readHandsets();
    const ha = sample("../../../../docs/examples/home_assistant.example.jsonc");
    apply({
        "home_assistant.jsonc": ha,
        "home_assistant_token_entry.json": sample("home_assistant_token_entry.test.json"),
    });
    selectDrive();
    assert.deepEqual(json(document("home_assistant")), json(ha));

    // A comment forces an ordinary install of the untouched defaults. This
    // is the expected binary, including hidden keys and resolved bindings.
    const map = "denon-rc1262/profile.jsonc";
    apply({ ["remotes/" + map]: "// First edit\n" + data(map) });
    see(/Remote pack active 1/);
    const reference = bank(flash(), 1);
    assert.equal(reference.toString("ascii", 4, 8), "RMT2");

    selectDrive();
    const room = json(original);
    room.remotes.disc = { profile: "my_disc", revision: 1, mode: "ip_only" };
    room.remotes.shield.hide_tags = [];
    const id = "panasonic-n2qaya000217";
    apply({
        "room.jsonc": JSON.stringify(room),
        "remotes/my_disc/profile.jsonc": data(id + "/profile.jsonc").replace(id, "my_disc"),
        "remotes/my_disc/face.svg": data(id + "/face.svg"),
    });
    see(/Remote pack active 0/);
    selectDrive();
    command("edit-handsets"); // Broken Denon and Shield files and a second private folder.
    see(/OTA host edited handsets/);
    wait(120);
    const edited = readHandsets();
    const privateFiles = Object.fromEntries(
        Object.entries(edited).filter(([name]) => name.startsWith("my_disc/") || name.startsWith("private/")),
    );
    assert.equal(Object.keys(privateFiles).length, 4);
    assert.equal(edited["denon-rc1262/face.svg"], undefined);
    // The first install left a good factory pack in the inactive bank.
    // Erase its header to prove the reset actually builds a fresh one.
    const damaged = flash();
    bank(damaged, 1).fill(0xff, 0, 4096);
    chip.load_firmware(damaged);
    board.powerCycle();

    openReset();
    const before = flash();
    tap(233, 411); // Cancel
    assert.ok(flash().equals(before), "Cancel changed flash");
    tap(233, 323);
    board.serial = "";
    tap(233, 263); // Confirm locally
    see(/OTA reset/);
    assert.ok(bank(flash(), 0).equals(bank(before, 0)));
    board.powerCycle(); // Request persisted but the inactive bank is not committed yet.
    see(/OTA wheel cleared/);
    assert.match(board.serial, /Remote pack verified 1/);
    assert.doesNotMatch(board.serial, /OTA defaults restored/);
    // Boot twice from the same interrupted commit. Damage only the selected
    // pack on the first branch, leaving its NVS selector intact.
    const committed = flash();
    const torn = Buffer.from(committed);
    bank(torn, 1)[23] ^= 1;
    chip.load_firmware(torn);
    board.powerCycle();
    see(/OTA defaults incomplete/);
    assert.doesNotMatch(board.serial, /OTA wheel cleared|OTA defaults restored|Remote pack verified/);
    assert.ok(flash().subarray(flashLayout.drive).equals(torn.subarray(flashLayout.drive)));
    console.log("A damaged factory pack left the USB volume and both handset banks untouched.");

    chip.load_firmware(committed);
    board.powerCycle(); // Settings committed, editable copies may be incomplete.
    see(/OTA defaults restored/);
    see(/OTA state menu/);
    assert.match(board.serial, /Remote pack active 1/);
    assert.match(board.serial, /OTA WiFi restored/);
    assert.doesNotMatch(board.serial, /Remote pack verified/);
    const reset = flash();
    assert.ok(bank(reset, 1).equals(reference));
    assert.ok(bank(reset, 0).equals(bank(before, 0)));
    console.log("Cancel and both reset interruptions passed. Factory pack matches a clean install.");

    selectDrive();
    assert.equal(document("room"), original);
    assert.deepEqual(json(document("home_assistant")), json(ha));
    assert.deepEqual(readHandsets(), { ...stock, ...privateFiles });
    sendFile(chip, Buffer.alloc(flashLayout.slotBytes, 0x5a));
    see(/OTA state copied/);
    assert.ok(flash().subarray(flashLayout.remotes).equals(reset.subarray(flashLayout.remotes)));
    board.powerCycle();
    see(/OTA state menu/);
    assert.doesNotMatch(board.serial, /OTA defaults|Remote pack verified/);
    console.log("Stock copies, two private folders and space for a full update survived.");

    wait(200);
    tap(233, 183);
    see(/OTA state login/);
    command("login pc");
    see(/OTA state armed/);
    command("ha-check");
    see(/^OTA ha-check /m);
    assert.deepEqual(JSON.parse(board.serial.match(/^OTA ha-check (.+)$/m)[1]), {
        states: { sub_a: "on", sub_b: "off" },
    });
    console.log("Saved Wi-Fi and Home Assistant credentials still read both test outlets after restore.");

    // Leave the 6 MiB file on the volume. Replacing a short drawing now
    // needs clusters from the update reserve. Do not overwrite its map first.
    board.powerCycle();
    selectDrive();
    const shortPair = {
        ["remotes/" + map]: "// A map to keep\n" + data(map),
        "remotes/denon-rc1262/face.svg": "short",
    };
    sendFile(chip, Buffer.from(JSON.stringify(shortPair)), "normal", "docs");
    see(/OTA state copied/);
    board.powerCycle();
    selectDrive();
    const crowded = readHandsets();
    assert.notEqual(crowded[map], stock[map]);
    board.powerCycle();
    openReset();
    board.serial = "";
    tap(233, 263);
    see(/OTA defaults incomplete/);
    see(/OTA state menu/);
    assert.match(board.serial, /Remote pack active 0/);
    const length = 4 + reference.readUInt32LE();
    assert.ok(bank(flash(), 0).subarray(0, length).equals(reference.subarray(0, length)));
    selectDrive();
    assert.deepEqual(readHandsets(), crowded);
    board.powerCycle();
    see(/OTA state menu/);
    assert.doesNotMatch(board.serial, /OTA defaults|Remote pack verified/);
    console.log("Low space preserved both source files. The installed pair recovered without a reset loop.");
} finally {
    chip.free();
}
