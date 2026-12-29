import { flashLayout } from "../../emulator/recovery.mjs";
// The virtual station answers a real outgoing PTR. No DNS or HA on the host.
import assert from "node:assert/strict";
import {
    chip,
    board,
    wait,
    tap,
    restart,
    origin,
    token,
    nvs,
    links,
    see,
    command,
    open,
    read,
    post,
    find,
    apply,
} from "./ha_board.mjs";

const cinema = { name: "Cinema", origin };
const http = { name: "Workshop", origin: "http://192.0.2.164:8123" };
const usb = () => Buffer.from(chip.flash_state().subarray(flashLayout.drive, flashLayout.remotes));

function search(mode, expected) {
    command("ha-search " + mode);
    see(/OTA mDNS query/);
    const value = JSON.parse(see(/^OTA ha-search (.+)$/m)[1]);
    see(/OTA state armed/);
    assert.deepEqual(value, { failed: false, servers: expected });
    assert.equal(board.serial.includes("OTA mDNS reply"), expected.length > 0);
    assert.doesNotMatch(
        board.serial,
        /Bearer |offline-ha-test-only|sealed:v1:|public\.example|192\.0\.2\.7\b/,
    );
    return value.servers;
}

try {
    for (const event of ["noip", "unplug"]) {
        open();
        const before = nvs();
        command("ha-search two");
        see(/OTA mDNS query/);
        chip.uart_input(new TextEncoder().encode(event + "\n"));
        see(/OTA state failed/);
        assert.match(board.serial, /OTA mDNS reply.*OTA LAN closed/s);
        if (event === "noip") assert.match(board.serial, /OTA station noip.*OTA mDNS reply/s);
        assert.doesNotMatch(board.serial, /Cinema|Workshop|OTA state wheelReview/);
        assert.ok(nvs().equals(before));
        restart();
    }
    console.log("Lost Wi-Fi and cancellation discarded late mDNS replies.");

    open();
    const initial = read(),
        before = nvs(),
        drive = usb();
    search("one", [cinema]);
    const pair = search("two", [http, cinema]);
    search("none", []);
    assert.deepEqual(read(), initial);
    assert.ok(nvs().equals(before) && usb().equals(drive), "Search changed stored settings");
    post(links, 422); // No search can authorize a link.
    post({ origin: http.origin, token }, 422, "draft link");
    assert.ok(find().switches.length); // Manual entry works after a silent scan.
    post(links, 202);
    tap(145, 347); // Decline the manual draft.
    open();
    assert.deepEqual(read(), initial);
    console.log("One, two and zero servers, HTTP refusal and manual entry passed.");

    const selected = pair.find((item) => item.origin.startsWith("https://"));
    assert.ok(post({ origin: selected.origin, token }, 200, "draft link").switches.length);
    post(links, 202);
    assert.ok(nvs().equals(before) && usb().equals(drive), "Only local approval may save the draft");
    apply();
    const active = read();
    assert.equal(active.origin, selected.origin);
    const switches = Object.fromEntries(active.roles.map(({ id, entity_id }) => [id, { entity_id }]));
    assert.deepEqual(switches, links.switches);
    search("none", []);
    assert.deepEqual(read(), active);
    assert.ok(find("").switches.length);
    const enrolled = nvs();
    command("ha-check");
    see(/OTA state loadingSettings/);
    chip.uart_input(new TextEncoder().encode("noip\n"));
    see(/OTA state failed/);
    assert.match(board.serial, /OTA station noip.*OTA LAN closed/s);
    assert.doesNotMatch(board.serial, /^OTA ha-check |OTA test-outlet|OTA test lighting activated/m);
    assert.ok(nvs().equals(enrolled));
    console.log("Losing Wi-Fi during a saved-link check closed Webmin and discarded the result.");
    restart();
    see(/OTA state menu/);
    // The state callback precedes draw(). Inject one tap only after the
    // restarted panel has actually shown UI pixels.
    see(/OTA theme [^\r\n]+\r?\n/);
    for (let i = 0; i < 100 && !board.ready; ++i) wait(10);
    assert.ok(board.ready, "The setup menu did not appear");
    tap(233, 307);
    see(/OTA state armed 2 USB drive/);
    const file = JSON.parse(see(/^OTA doc home_assistant\.jsonc rw (.+)$/m)[1]);
    assert.deepEqual(JSON.parse(file.replace(/^\/\/.*$/gm, "")), { origin: active.origin, switches });
    assert.ok(!usb().includes(token) && !nvs().includes(token));
    console.log("After approval and reboot, Webmin, HTTPS token reuse and USB agree.");
} finally {
    chip.free();
}
