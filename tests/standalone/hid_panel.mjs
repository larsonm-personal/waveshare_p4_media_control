// Isolated radio fixtures. Only private touch events can change a binding.
import assert from "node:assert/strict";

export function inputPanel(room) {
    async function tap(x, y) {
        room.board.pointer({ x, y });
        room.board.pointer(null);
        await room.advance(290);
    }
    async function page(name) {
        const { dial } = await room.api("state");
        if (dial.page !== name) await room.api("input", { page: name, version: dial.version });
        await room.advance(420);
    }
    async function open() {
        await page("network");
        await tap(233, 289);
        await tap(233, 359);
        await tap(139, 287);
        await tap(233, 185);
    }
    async function send(...bytes) {
        room.trial([0, 66, ...bytes]);
        await room.advance(170);
    }
    async function callback(op, link, expected, ...bytes) {
        const start = room.board.serial.length;
        room.trial([0, 66, op, link, ...bytes]);
        const line = () => room.board.serial.slice(start).match(/HID trial (\w+)\s/);
        await room.until(line, "HID callback " + op, 3000);
        assert.equal(line()[1], expected);
    }
    const attach = (token, device, role, expected = "attached") => callback(2, token, expected, device, role);
    const click = (token, value, expected = "idle") => callback(3, token, expected, 44, 2, 7, 0, value);
    const title = () => Buffer.from(room.board.pixels.subarray(932 * 66, 932 * 104));
    const done = () => tap(233, 350);
    const confirm = () => tap(316, 350);
    async function save(scan, role, replace = false) {
        await open();
        if (replace) await tap(233, 251);
        const keyboard = role === 1;
        const device = keyboard ? 85 : 44;
        const link = scan + 20;
        const event = (op, ...bytes) => send(op, link, scan, 0, 0, 0, device, ...bytes);
        await tap(233, keyboard ? 227 : 297);
        await event(6, role, 1, ...Buffer.from("Input"));
        await tap(233, 183);
        await event(7, 0, 0, 0, 0);
        await confirm();
        await event(8, role, 7);
        const before = title();
        const report = (token, key) =>
            send(
                3,
                token,
                device,
                2,
                keyboard ? 0 : 7,
                0,
                ...(keyboard ? [key ? 1 : 0, 0, key, 0, 0, 0, 0, 0] : [key]),
            );
        const press = keyboard ? 11 : 8;
        await report(link, press);
        await report(link, 0);
        await report(link - 1, press);
        assert.ok(before.equals(title()), "Held key or stale link passed the local test");
        await report(link, press);
        assert.ok(!before.equals(title()), "Fresh press did not unlock Save");
        if (!keyboard) await tap(233, 243);
        await confirm();
        await done();
        assert.equal((await room.api("state")).dial.page, "network");
        await page("home");
    }
    async function forget() {
        await open();
        await tap(233, 319);
        await confirm();
    }
    const player = async (...bytes) => {
        room.trial([0, 80, ...bytes]);
        await room.advance(210);
    };
    async function select(token, peer, phone) {
        await page("network");
        await tap(233, 289);
        await tap(233, 359);
        await tap(139, 287);
        await tap(233, 261);
        if (!phone) {
            await tap(233, 300);
            await confirm();
        }
        await tap(233, phone ? 227 : 297);
        await player(1, token, peer, phone ? 1 : 2, 0, 0, 0, 2, 42, 0, 0);
        await confirm();
        await player(2, token, peer, 7);
        await confirm();
        await tap(233, 369);
        await page("home");
    }
    return {
        player,
        select,
        tap,
        page,
        open,
        title,
        send,
        callback,
        attach,
        click,
        done,
        confirm,
        save,
        forget,
    };
}
