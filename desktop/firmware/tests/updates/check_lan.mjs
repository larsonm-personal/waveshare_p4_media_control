import { flashLayout } from "../../emulator/recovery.mjs";
// Exercise the temporary HTTPS listener and permissions on the signed P4.
// The browser controls are absent. Rejected writes must leave slot B alone.
import assert from "node:assert/strict";
import { X509Certificate } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { openBoard } from "../test_board.mjs";
import { sendFile, sendPassword } from "../../emulator/ota_host.mjs";

// An SDK build also has a third, independent reference for the leaf fingerprint.
const expected = process.env.IDF_PATH
    ? new X509Certificate(
          readFileSync(
              resolve(
                  process.env.IDF_PATH,
                  "examples/protocols/https_server/simple/main/certs/servercert.pem",
              ),
          ),
      ).fingerprint256.replaceAll(":", "")
    : null;
const { chip, board, wait, tap, restart } = await openBoard(process.argv.slice(2));
const command = (line) => chip.uart_input(new TextEncoder().encode(line + "\n"));

function see(pattern) {
    for (let i = 0; i < 300; ++i) {
        if (pattern.test(board.serial)) return;
        if (/OTA error|Guru Meditation|abort\(\)/.test(board.serial)) break;
        wait(50);
    }
    throw Error("Missing " + pattern + "\n" + board.serial.slice(-750));
}
function open() {
    see(/OTA state menu/);
    wait(200);
    board.serial = "";
    tap(233, 183);
    see(/OTA state login/);
    assert.match(board.serial, /OTA LAN opened on lo0/);
    const peer = board.serial.match(/OTA HTTPS certificate ([A-F0-9]{64})\b/)?.[1];
    assert.ok(peer, "Missing TLS peer certificate");
    if (expected) assert.equal(peer, expected);
    see(/OTA LAN time 3[56]\d\d/);
    see(/OTA LAN retry 0\b/);
    return peer;
}

function viewCertificate(peer) {
    wait(200);
    const signIn = Buffer.from(board.pixels);
    board.serial = "";
    tap(233, 296);
    see(/OTA LAN certificate /);
    assert.equal(board.serial.match(/OTA LAN certificate (\S+)/)[1], peer);
    assert.ok(!signIn.equals(board.pixels));
    assert.doesNotMatch(board.serial, /OTA HTTPS login|OTA state armed|OTA LAN closed/);
}
let theme;
function login(peer, code) {
    board.serial = "";
    if (peer === "typed" || peer === "mistyped")
        sendPassword(
            chip,
            new TextEncoder().encode(peer === "typed" ? "TEST2-TRJAL-ABCD3-45678" : "bad-trial-input"),
        );
    else command("login " + peer);
    if (peer === "webtest") {
        // Allow each stage its own deadline. Each request opens a TLS connection.
        see(/OTA HTTPS style /);
        see(/OTA HTTPS private live 401/);
    }
    see(new RegExp("OTA HTTPS login " + code + "\\b"));
    see(code === 200 ? /OTA state armed/ : /OTA state login/);
    if (peer === "guest4") assert.match(board.serial, /OTA HTTPS guest page 403/);
    if (peer === "typed" || peer === "mistyped")
        assert.doesNotMatch(board.serial, /OTA HTTPS (private|style)/);
    if (peer === "webtest") {
        assert.match(board.serial, /OTA HTTPS private display 401/);
        assert.match(board.serial, /OTA HTTPS private live 401/);
        assert.match(board.serial, /OTA HTTPS private dial 401/);
        assert.match(board.serial, /OTA HTTPS private pages 401/);
        assert.match(board.serial, /OTA HTTPS private scenes 401/);
        assert.match(board.serial, /OTA HTTPS private room 401/);
        assert.match(board.serial, /OTA HTTPS private ha 401/);
        assert.match(board.serial, /OTA HTTPS private ha-search 401/);
        assert.match(board.serial, /OTA HTTPS private ha-check 401/);
        assert.equal(board.serial.match(/OTA HTTPS style (.*)/)?.[1], theme);
        console.log("The HTTPS sign-in page uses the running dial theme.");
    }
    assert.doesNotMatch(board.serial, /TEST2-TRJAL-ABCD3-45678|bad-trial-input|X-Puck-Session|X-Puck-Upload/);
}
function refused(reason) {
    see(new RegExp("OTA error " + reason));
    assert.match(board.serial, /OTA LAN closed/);
    assert.doesNotMatch(board.serial, /OTA HTTPS staging|OTA offer|OTA state installing/);
    wait(200);
    tap(233, 337);
}

try {
    see(/OTA state menu/);
    assert.doesNotMatch(board.serial, /OTA LAN opened/);
    // Mount can report the menu one emulator slice before the complete CSS line.
    see(/OTA theme [^\r\n]+\r?\n/);
    theme = board.serial.match(/OTA theme (.*)/)?.[1];
    assert.match(theme, /^--fg:#[0-9A-F]{6};.*--meter:\d+px;$/);
    const slot = () => Buffer.from(chip.flash_state().subarray(flashLayout.second, flashLayout.drive));
    const original = slot();

    const peer = open();
    viewCertificate(peer);
    tap(233, 296); // Back
    see(/OTA LAN retry 0\b/);
    command("cable");
    see(/OTA busy/);
    assert.doesNotMatch(board.serial, /OTA bulk ready/);
    for (const peer of ["guest4", "guest6", "mapped"]) login(peer, 403);
    login("pc", 200);
    command("lastseconds");
    see(/OTA LAN time 5\b/);
    see(/OTA LAN expired/);
    see(/OTA LAN closed/);
    console.log("Guest IPv4, IPv6 and mapped IPv4 refused. Window expired.");

    viewCertificate(open());
    command("lastseconds");
    see(/OTA LAN time 5\b/);
    see(/OTA LAN expired/);
    see(/OTA LAN closed/);
    viewCertificate(open());
    command("switchwifi");
    see(/OTA LAN changed/);
    see(/OTA LAN closed/);
    viewCertificate(open());
    tap(233, 354);
    see(/OTA LAN closed/);
    console.log(
        "TLS peer and dial fingerprints match. Expiry, network change and local stop passed on the certificate page.",
    );

    open();
    for (const delay of [1, 2, 4, 8, 10, 10]) {
        login("wrong", 401);
        assert.match(board.serial, new RegExp("OTA HTTPS wait " + delay + "\\b"));
        see(new RegExp("OTA LAN retry " + delay + "\\b"));
        // A second TLS handshake can outlast a one-second delay in ESP-EMU.
        // The core test checks the exact boundary for every step.
        if (delay >= 4) {
            login("pc", 429);
            assert.doesNotMatch(board.serial, /OTA state armed/);
        }
        if (delay === 4) {
            viewCertificate(peer);
            // Wait here while the retry countdown reaches zero.
            see(/OTA LAN retry 0\b/);
            tap(233, 296);
        }
        if (delay === 8) {
            wait(200);
            tap(233, 354);
            see(/OTA LAN closed/);
            see(/OTA state menu/);
            wait(200);
            board.serial = "";
            tap(233, 183);
            see(/OTA state login/);
            login("pc", 429);
        }
        see(/OTA LAN retry 0\b/);
    }
    login("pc", 200);
    command("switchwifi");
    see(/OTA LAN changed/);
    see(/OTA LAN closed/);
    console.log("Login cooldown, reopen, recovery and Wi-Fi change passed.");
    open();
    login("mistyped", 401);
    assert.match(board.serial, /OTA HTTPS wait 1\b/);
    see(/OTA LAN retry 0\b/);
    login("typed", 200);
    wait(200);
    tap(233, 354);
    see(/OTA LAN closed/);

    open();
    login("webtest", 200);
    wait(200);
    tap(233, 354);
    see(/OTA LAN closed/);
    open();
    restart();
    see(/OTA state menu/);
    assert.doesNotMatch(board.serial, /OTA LAN opened|OTA state armed/);
    console.log("Login limit, local closure and restart passed.");

    open();
    login("pc", 200);
    command("file 0 0 normal");
    refused("Invalid size");

    for (const fault of ["origin", "nogrant", "nosession"]) {
        open();
        login("pc", 200);
        sendFile(chip, new Uint8Array(448), fault);
        refused(fault === "nosession" ? "Session required" : "Upload refused");
    }
    assert.ok(slot().equals(original), "Denied upload changed the inactive slot");
    console.log("Unauthorized requests left the inactive slot unchanged.");
} finally {
    chip.free();
}
