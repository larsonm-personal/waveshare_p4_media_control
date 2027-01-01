// Open the AP-only form with the same local taps as a user. Lease
// notifications alone must never be able to approve a new network.
export function phoneSetup(room) {
    async function touch(x, y, ms = 330) {
        room.board.pointer({ x, y });
        room.board.pointer(null);
        await room.advance(ms);
    }
    async function open() {
        const { dial } = await room.api("dial");
        if (dial.page !== "network") await room.api("input", { version: dial.version, page: "network" });
        await room.advance(420);
        await touch(233, 289);
        await touch(233, 359);
        await touch(315, 357);
        await touch(316, 350, 850);
    }
    return { open, touch };
}
