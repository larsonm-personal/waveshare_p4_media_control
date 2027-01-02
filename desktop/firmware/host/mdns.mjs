function label(name) {
    return Buffer.concat([Buffer.of(name.length), Buffer.from(name)]);
}
function dns(name) {
    return Buffer.concat([...name.split(".").map(label), Buffer.of(0)]);
}
function record(name, type, data) {
    return Buffer.concat([dns(name), Buffer.of(0, type, 0, 1, 0, 0, 0, 120, 0, data.length), data]);
}
// Synthetic DNS-SD service with an address supplied by the LAN. An
// advertised URL must never redirect the picker to a different machine.
export function replyPacket(service, title, port, ip, url) {
    const kind = service + "._tcp.local";
    const instance = title + "." + kind;
    const host = title + ".local";
    return Buffer.concat([
        Buffer.from("000084000000000100000003", "hex"),
        record(kind, 12, dns(instance)),
        record(instance, 33, Buffer.concat([Buffer.of(0, 0, 0, 0, port >>> 8, port & 255), dns(host)])),
        record(instance, 16, label("internal_url=" + url)),
        record(host, 1, Buffer.from(ip.split(".").map(Number))),
    ]);
}
