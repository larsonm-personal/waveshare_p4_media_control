// The interactive host and standalone checks use the same guest TCP stack,
// UART link and opaque HTTPS forwarder. Only the supplied network can route.
import { once } from "node:events";
import { openPuck } from "./open.mjs";
import { link } from "./network.mjs";

export async function openGuest(folder, image, station, media, { route, datagram }) {
    const adapter = await link({
        guest: station.ip,
        gateway: station.gateway,
        prefix: station.prefix,
        storage: media,
        route,
        datagram,
    });
    let cable;
    const { chip, board } = await openPuck(folder, image, {
        peer(chip) {
            cable = adapter.attach(chip);
            return cable;
        },
        prepare: media.prepare,
    });
    const server = adapter.forward(18443, (ip) => ip === "127.0.0.1");
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return { chip, board, server, cable, adapter };
}
