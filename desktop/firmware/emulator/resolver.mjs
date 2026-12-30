// The virtual gateway answers the guest's single IPv4 DNS questions.
// The firmware still owns hostname verification and the HTTP request.
// Never offer a route outside the selected station's subnet.
import { lookup } from "node:dns/promises";
import { isIPv4 } from "node:net";

function question(data) {
    if (data.length < 17 || data.length > 512 || data.readUInt16BE(4) !== 1 || data[2] & 0xf8) return null;
    const labels = [];
    let at = 12;
    while (at < data.length && data[at]) {
        const length = data[at++];
        if (length > 63 || at + length > data.length) return null;
        const label = data.toString("latin1", at, at + length);
        if (!/^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?$/i.test(label)) return null;
        labels.push(label);
        at += length;
    }
    if (!labels.length || at + 5 > data.length || at > 265 || data.readUInt32BE(at + 1) !== 0x00010001)
        return null;
    return { name: labels.join("."), end: at + 5 };
}

export function resolver(gateway, allowed, search = lookup) {
    let busy = 0;
    return async function query({ host, port, data }, reply) {
        if (host !== gateway || port !== 53 || busy >= 8) return;
        const q = question(data);
        if (!q) return;
        let address,
            error = 0;
        ++busy;
        try {
            const results = await search(q.name, { family: 4, all: true });
            address = results.find((r) => isIPv4(r.address) && allowed(r.address))?.address;
        } catch (e) {
            error = e?.code === "ENOTFOUND" ? 3 : 2;
        } finally {
            --busy;
        }
        const response = Buffer.alloc(q.end + (address ? 16 : 0));
        data.copy(response, 0, 0, 2);
        response.writeUInt16BE(0x8080 | (data.readUInt16BE(2) & 0x0100) | error, 2);
        response.writeUInt16BE(1, 4);
        data.copy(response, 12, 12, q.end);
        if (address) {
            response.writeUInt16BE(1, 6);
            response.writeUInt16BE(0xc00c, q.end);
            response.writeUInt32BE(0x00010001, q.end + 2);
            response.writeUInt32BE(5, q.end + 6);
            response.writeUInt16BE(4, q.end + 10);
            response.set(address.split(".").map(Number), q.end + 12);
        }
        reply(gateway, 53, response);
    };
}
