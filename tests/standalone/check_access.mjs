import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
const drive = new Map();
let s;
const grouped = "ABCDE-FGHJK-LMNPQ-RSTUV";
const boot = async (options = {}) => {
    s = await openRoom(folder, image, { drive, ...options });
    await s.until(() => s.board.ready && s.board.serial.includes("Webmin ready"), "startup");
    const { content } = await s.http("/api/ready");
    assert.deepEqual(Object.keys(content), ["build"]);
};

async function tap() {
    s.board.pointer({ x: 233, y: 289 });
    s.board.pointer(null);
    await s.advance(460);
}
function clean(data) {
    for (const text of [password, grouped])
        assert.equal(data.includes(text), false, "A credential left the display");
}

try {
    await boot();
    const first = s.fingerprint;
    await s.api("login", { password: "ABCDE-FGHJK-LMNPQ-RSTUW" }, 401);
    await s.api("login", { password }, 429);
    await s.advance(1050);
    const page = await s.http("/");
    assert.equal(page.headers["x-frame-options"], "DENY");
    assert.match(page.headers["content-security-policy"], /frame-ancestors 'none'/);
    const session = await s.http("/api/login", { password: grouped.toLowerCase() });
    assert.equal(session.status, 200);
    assert.ok(session.headers["set-cookie"][0].endsWith("HttpOnly; Secure; SameSite=Strict"));
    const view = await s.api("state");
    assert.equal(view.dial.page, "network");
    const before = Buffer.from(s.board.pixels);
    const event = { version: view.dial.version, gesture: "touch 233 289 233 289" };
    await s.api("input", event);
    await s.advance(200);
    assert.ok(before.equals(s.board.pixels), "Browser gesture opened local password");
    await tap();
    assert.ok(!before.equals(s.board.pixels), "Local tap did not show the password");
    const visible = await s.api("state");
    clean(JSON.stringify(visible));
    const publicView = await s.api("dial");
    clean(JSON.stringify(publicView));
    assert.deepEqual(view.dial.commands, publicView.dial.commands);
    assert.deepEqual(view.dial.commands, visible.dial.commands);
    await tap();
    assert.ok(before.equals(s.board.pixels), "Second local tap did not hide the password");
    await tap();
    await s.api("input", { version: visible.dial.version, page: "home" });
    const back = await s.api("state");
    await s.api("input", { version: back.dial.version, page: "network" });
    await s.advance(350);
    assert.ok(before.equals(s.board.pixels), "Password remained visible across page changes");
    await tap();
    await s.advance(28000);
    assert.ok(!before.equals(s.board.pixels), "Local password closed early");
    await s.advance(2300);
    assert.ok(before.equals(s.board.pixels), "Local password survived its 30-second window");
    // Opt in separately. These use the guest clock without altering the
    // installed timeouts or giving the firmware a PC time service.
    if (process.argv.includes("--expiry")) {
        const setup = await s.api("allow-pairing", { allow: true, password });
        assert.ok(setup.pairing);
        await s.advance(301000);
        const closed = await s.api("dial");
        assert.equal(closed.pairing, false);
        assert.notEqual(closed.dial.version, setup.dial.version);
        await s.api("input", { version: setup.dial.version, page: "home" }, 409);
        await s.api("discover", { device: "all" }, 403);
        console.log("Five-minute setup window expired without browser polls.");
        await s.advance(901000);
        await s.api("state", undefined, 401);
        console.log("Idle login expired without browser polls.");
    }
    clean(s.board.serial);
    for (const bytes of drive.values()) clean(bytes.toString());
    clean(s.flash.nvs);
    const saved = s.flash;
    await s.stop();
    console.log("Local password reveal, browser isolation, retry limit and public files passed.");
    const random = Buffer.alloc(20, 21);
    await boot({ saved, random });
    assert.ok(first && s.fingerprint === first, "Existing device changed identity");
    await s.api("login", { password });
    await s.stop();
    await boot({ random });
    assert.ok(s.fingerprint && first !== s.fingerprint, "New devices share an identity");
    await s.api("login", { password }, 401);
    console.log("Persistent login and certificate. Fresh device uses a new identity.");
    process.exit(0);
} catch (e) {
    console.error(e.message, s?.board.serial.slice(-480));
    process.exit(1);
}
