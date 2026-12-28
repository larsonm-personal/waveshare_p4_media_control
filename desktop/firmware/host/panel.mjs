// This local monitor is the equivalent of physical access to the board.
// Never include these routes, frames or GPIO controls in LAN Webmin.
import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import { WebSocketServer } from "../../../third_party/web/network.mjs";
import { once } from "node:events";

const files = new Map([
    ["/", "./panel.html"],
    ["/panel.js", "./panel.js"],
    ["/usb.js", "./usb.js"],
    ["/panel.css", "./panel.css"],
    ...["shell.css", "panel_pixels.js", "screen.js"].map((file) => ["/" + file, "../shared/" + file]),
]);
const mime = { html: "text/html; charset=utf-8", css: "text/css", js: "text/javascript" };
export async function panel(port, receive, usb) {
    let status, frame;
    const output = [];
    const host = "127.0.0.1";
    const server = createServer();
    server.listen(port, host);
    await once(server, "listening");
    const address = host + ":" + server.address().port;
    server.on("request", (req, res) => {
        const file = files.get(req.url);
        if (req.headers.host !== address || !file || req.method !== "GET") {
            res.writeHead(404);
            res.end();
            return;
        }
        res.writeHead(200, {
            "Content-Type": mime[file.split(".").at(-1)],
            "X-Media-Puck": "ESP-EMU",
            "Content-Security-Policy":
                "default-src 'self'; img-src 'self' data:; connect-src ws://" +
                address +
                "; frame-ancestors 'none'; object-src 'none'",
            "Cache-Control": "no-store",
            "X-Content-Type-Options": "nosniff",
            "Referrer-Policy": "no-referrer",
        });
        res.end(readFileSync(new URL(file, import.meta.url)));
    });
    const ws = new WebSocketServer({ noServer: true, maxPayload: 3 * 1024 * 1024 });
    server.on("upgrade", (req, socket, head) => {
        if (
            req.headers.host !== address ||
            req.headers.origin !== "http://" + address ||
            req.url !== "/panel"
        ) {
            socket.destroy();
            return;
        }
        ws.handleUpgrade(req, socket, head, (client) => {
            if (status) client.send(status);
            if (frame) client.send(frame);
            for (const entry of output) client.send(entry);
            client.on("error", () => client.terminate());
            client.on("close", () => {
                if (!ws.clients.size) {
                    frame = undefined;
                    receive({ type: "monitor", active: false });
                }
            });
            client.on("message", async (bytes) => {
                try {
                    const evt = JSON.parse(bytes.toString());
                    // Only the requesting local panel sees this reply. Never broadcast file contents.
                    if (evt.type === "usb") {
                        const result = await usb(evt);
                        if (client.readyState === client.OPEN)
                            client.send(JSON.stringify({ type: "usb", ...result }));
                        return;
                    }
                    if (
                        bytes.length <= 256 &&
                        ["turn", "touch", "release", "share", "restart", "quit"].includes(evt.type)
                    )
                        receive(evt);
                } catch {
                    client.close();
                }
            });
            receive({ type: "monitor", active: true });
        });
    });
    return {
        address,
        get active() {
            return ws.clients.size > 0;
        },
        show(data) {
            if (data.type === "screen" && !ws.clients.size) return;
            const value = data.type === "screen" ? data.pixels : JSON.stringify(data);
            if (data.type === "screen") frame = value;
            if (data.type === "status") {
                status = value;
                if (data.starting) frame = undefined;
            }
            if (data.type === "output") {
                output.push(value);
                if (output.length > 64) output.shift();
            }
            for (const client of ws.clients) {
                if (client.readyState === client.OPEN && client.bufferedAmount < 1024 * 1024)
                    client.send(value);
            }
        },
        close() {
            for (const client of ws.clients) client.terminate();
            ws.close();
            server.close();
        },
    };
}
