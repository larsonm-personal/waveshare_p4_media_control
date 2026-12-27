// Signed P4 + Webmin + a loopback HA server. No LAN or actual accounts.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { openBoard } from "../test_board.mjs";
import { sendFile } from "../../emulator/ota_host.mjs";

const { chip, board, wait, tap, restart } = await openBoard(process.argv.slice(2));
board.allowRestart = true;
const origin = "https://192.0.2.163:8444";
const entry = readFileSync(new URL("home_assistant_token_entry.test.json", import.meta.url), "utf8");
const token = JSON.parse(entry).token;
const cases = new URL("../../../../modules/ha_client/tests/token_cases.json", import.meta.url);
export const tokenCases = JSON.parse(readFileSync(cases, "utf8")).map(({ token, repeat = 1, valid }) => ({
    token: token.repeat(repeat),
    valid,
}));
const nvs = () => Buffer.from(chip.flash_state().subarray(0x9000, 0x1d000));
const left = { entity_id: "switch.rack_left" },
    right = { entity_id: "switch.rack_right" };
const links = { switches: { sub_a: left, sub_b: right } };
function see(pattern) {
    for (let i = 0; i < 500; ++i) {
        const match = board.serial.match(pattern);
        if (match) return match;
        if (/OTA error|Guru Meditation|abort\(\)|assert failed|stack overflow/i.test(board.serial)) break;
        wait(50);
    }
    throw Error("Missing " + pattern + "\n" + board.serial.slice(-1600));
}
function command(line) {
    assert.ok(!board.serial.includes(token));
    board.serial = "";
    chip.uart_input(new TextEncoder().encode(line + "\n"));
}
function open() {
    see(/OTA state menu/);
    wait(200);
    board.serial = "";
    tap(233, 183);
    see(/OTA state login/);
    see(/OTA LAN retry 0\b/);
    command("login pc");
    see(/OTA state armed/);
}
function read(section = "ha") {
    command(section);
    const value = JSON.parse(see(new RegExp("^OTA " + section + " (.+)$", "m"))[1]);
    see(/OTA state armed/);
    assert.doesNotMatch(JSON.stringify(value), /offline-ha-test-only|sealed:v1:|Bearer /);
    return value;
}
function post(body, status, action = "link", fault = "normal") {
    board.serial = "";
    sendFile(chip, Buffer.from(JSON.stringify(body)), fault, action);
    const preview = action === "draft link";
    const section = preview
        ? "draft"
        : action === "link"
          ? "ha"
          : action === "tile"
            ? "scenes"
            : action === "bind"
              ? "pages"
              : action;
    see(new RegExp("OTA HTTPS " + section + " " + status + "\\b"));
    if (status === 202) see(/OTA state wheelReview/);
    else see(/OTA state armed/);
    wait(130);
    assert.ok(!board.serial.includes(token));
    assert.doesNotMatch(board.serial, /Bearer |sealed:v1:|switch\/turn_/);
    if (preview && status === 200) return JSON.parse(see(/^OTA draft (.+)$/m)[1]);
    return null;
}
function find(credential = token) {
    return post({ origin, token: credential }, 200, "draft link");
}
function apply() {
    tap(313, 347);
    open();
}

export {
    chip,
    board,
    wait,
    tap,
    restart,
    origin,
    entry,
    token,
    nvs,
    left,
    right,
    links,
    see,
    command,
    open,
    read,
    post,
    find,
    apply,
};
