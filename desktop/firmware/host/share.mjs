// Reuse a running board when the Share shortcut is clicked a second time.
import { WebSocket } from "../../../third_party/web/network.mjs";
const address = "127.0.0.1:18442";
const client = new WebSocket("ws://" + address + "/panel", { origin: "http://" + address });
const timer = setTimeout(() => client.terminate(), 30000);
client.on("error", () => {
    process.exitCode = 1;
});
client.on("message", (bytes, binary) => {
    if (binary) return;
    const state = JSON.parse(bytes);
    if (state.type !== "status" || state.starting) return;
    if (state.share) client.send(JSON.stringify({ type: "share" }));
    client.close();
});
client.on("close", () => clearTimeout(timer));
