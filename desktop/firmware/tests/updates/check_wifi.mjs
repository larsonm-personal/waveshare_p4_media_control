import { flashLayout } from "../../emulator/recovery.mjs";
// Exercise the P4's shared USB drive, local review, crypto and NVS.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openDriveBoard } from "./drive_board.mjs";
import { sendFile } from "../../emulator/ota_host.mjs";

const inputs = process.argv.slice(2);
let { chip, board, wait, tap, restart, see, selectDrive, command } = await openDriveBoard(inputs);
const example = readFileSync(new URL("../../../../wifi.example.json", import.meta.url), "utf8");
const form = readFileSync(
    new URL("../../../../modules/wifi_settings/wifi_password_entry.template.json", import.meta.url),
);
const flash = () => Buffer.from(chip.flash_state());
const drive = () => flash().subarray(flashLayout.drive, flashLayout.remotes);
const appSlots = () => flash().subarray(0x20000, flashLayout.drive);
const ssid = "Test room";
const password = "Trial-only private credential";
const make = (name = ssid, secret = password, time_server = "") =>
    JSON.stringify({ version: 1, wifi: { ssid: name, password: secret, time_server } });
const nvs = () => flash().subarray(0x9000, 0x1d000);
function clean() {
    assert.ok(!nvs().includes(password), "Wi-Fi password written to private settings");
    assert.ok(!board.serial.includes(password) && !board.serial.includes(ssid), "Credentials in UART");
}
function blank() {
    assert.ok(drive().includes(form), "Missing blank template in the FAT partition");
    clean();
}
function openDrive() {
    selectDrive();
    assert.match(board.serial, /OTA drive wifi_password_entry\.json ready/);
    blank();
}
function copy(file, fault = "normal") {
    openDrive();
    sendFile(chip, Buffer.from(file), fault, "edit");
    see(/OTA state copied/);
    if (fault === "readonly") see(/OTA host read-only wifi_password_entry\.json/);
    assert.ok(drive().includes(file), "Edit did not reach the shared volume");
    assert.doesNotMatch(board.serial, /OTA WiFi review|OTA WiFi saved/);
    clean();
}
function review(file, fault) {
    copy(file, fault);
    command("eject");
    see(/OTA state wifiReview/);
    wait(160);
    blank();
    assert.doesNotMatch(board.serial, /OTA offer|OTA state installing|OTA WiFi saved/);
}
function approve() {
    tap(313, 347);
    see(/OTA WiFi saved sealed:v1/);
    see(/OTA state menu/);
    clean();
}
function reject(file, reason, fault) {
    const before = nvs();
    copy(file, fault);
    command("eject");
    see(new RegExp("OTA error " + reason));
    blank();
    assert.ok(nvs().equals(before), "Rejected settings changed NVS");
    wait(160);
    tap(233, 337);
}
function saved() {
    // In the simulator the private NVS partition is visible to this test.
    // Look only at the JSON value. Never print keys or extracted records.
    const data = nvs();
    const offset = data.lastIndexOf('{"version":1,"wifi":');
    assert.ok(offset >= 0, "Missing Wi-Fi settings");
    const json = JSON.parse(data.toString("utf8", offset, data.indexOf(0, offset)));
    assert.match(json.wifi.password, /^sealed:v1:/);
    return json;
}

try {
    see(/OTA state menu/);
    assert.match(board.serial, /OTA WiFi unconfigured/);
    const before = nvs(),
        apps = appSlots();
    openDrive();
    command("eject");
    see(/OTA state menu/);
    // Both the original form and an editor's whitespace changes are a no-op.
    for (const empty of [form, "\ufeff" + make("", "") + "\r\n"]) {
        copy(empty);
        command("eject");
        see(/OTA state menu/);
        blank();
        assert.doesNotMatch(board.serial, /wifiReview|OTA offer/);
    }
    copy(make(), "readonly");
    restart();
    see(/OTA state menu/);
    assert.match(board.serial, /OTA WiFi unconfigured/);
    openDrive(); // Discard the interrupted file before the next host sees it.
    assert.doesNotMatch(board.serial, /OTA WiFi review/);
    command("eject");
    see(/OTA state menu/);
    review(make(), "extra"); // Ignore unrelated JSON beside the named file.
    assert.ok(before.equals(nvs()), "Private settings changed before approval");
    tap(145, 347);
    see(/OTA state menu/);
    blank();
    assert.ok(before.equals(nvs()), "Cancel wrote to NVS");
    reject(make(ssid, ""), "Check Wi-Fi password");
    reject(make("", password), "Invalid network name");
    reject(make() + " ".repeat(1024), "Settings over 1 KiB");
    reject(make(ssid, password, "192.0.2.8:123"), "Check time server IPv4 address");
    reject(make(ssid, "short"), "Check Wi-Fi password");
    reject(make() + " trailing", "Invalid settings JSON");
    reject(make().replace('"version":1', '"version":2'), "Unknown settings version");
    reject(make(ssid, "sealed:v1:AAAA"), "Cannot unlock password");
    console.log(
        "Shared drive, restored template, empty edits, restart before eject, cancel and invalid files passed.",
    );

    review(make(ssid, password, "192.0.2.8"), "readonly");
    approve();
    const first = saved();
    assert.equal(first.wifi.ssid, ssid);
    assert.equal(first.wifi.time_server, "192.0.2.8");
    restart();
    see(/OTA state menu/);
    assert.match(board.serial, /OTA WiFi restored/);
    clean();
    wait(200);
    // A new SSID does not grant webmin access on that network.
    board.serial = "";
    tap(233, 183);
    see(/OTA error Check Wi-Fi access/);
    assert.doesNotMatch(board.serial, /OTA LAN opened/);
    tap(233, 337);
    const sealed = first.wifi.password;
    reject(make("Different network", sealed, "192.0.2.8"), "Cannot unlock password");
    reject(make(ssid, sealed, "192.0.2.9"), "Cannot unlock password");
    reject(
        make(ssid, sealed.slice(0, 16) + (sealed[16] === "a" ? "b" : "a") + sealed.slice(17), "192.0.2.8"),
        "Cannot unlock password",
    );
    review(JSON.stringify(first));
    assert.match(board.serial, /OTA WiFi review sealed/);
    approve();
    assert.notEqual(saved().wifi.password, sealed, "Reused a nonce");
    console.log("Sealed JSON reloaded. Wi-Fi change, tampering and fresh encryption passed.");

    review(example);
    approve();
    restart();
    see(/OTA state menu/);
    assert.match(board.serial, /OTA WiFi restored/);
    assert.ok(apps.equals(appSlots()), "Wi-Fi import changed an app slot");
    assert.ok(!nvs().includes(JSON.parse(example).wifi.password), "Plaintext password reached NVS");
    blank();
    wait(160);
    tap(233, 183);
    see(/OTA state login/);
    console.log("Saved sample restored. Test LAN access available. Both app slots unchanged.");

    chip.free();
    ({ chip, board, wait, tap, restart, see, selectDrive, command } = await openDriveBoard(inputs));
    see(/OTA state menu/);
    reject(JSON.stringify(first), "Cannot unlock password");
    review(make());
    approve();
    reject(JSON.stringify(first), "Cannot unlock password");
    console.log("A second puck refused the first puck's record before and after its own provisioning.");
} finally {
    chip.free();
}
