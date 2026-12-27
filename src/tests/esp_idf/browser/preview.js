/* global bindDial, byId, decode, describe, paint */
/* exported busy, send, turn */

let page;
// Each response is a complete snapshot. Preserve touch order and combine
// adjacent turns in one direction while a frame is in flight.
let worker,
    busy = true;
const queue = [];
function dispatch() {
    if (busy || !queue.length) return;
    busy = true;
    document.body.dataset.busy = "true";
    const next = queue.shift();
    worker.postMessage({ command: typeof next === "number" ? "k " + next : next });
}
function send(command) {
    if (command === "reset") queue.length = 0;
    const last = queue.at(-1);
    if (typeof command === "number" && typeof last === "number" && last * command > 0)
        queue[queue.length - 1] += command;
    else queue.push(command);
    dispatch();
}
const { turn, resetRim } = bindDial({
    rotate: send,
    drag: () => page === "Settings",
    pointer(kind, x, y) {
        if (kind === "cancel") send("c");
        else send(kind[0] + " " + x + " " + y);
    },
});
byId("blank").onclick = () => send(page === "Dark" ? "t 233 233" : "b");
byId("reset").onclick = () => {
    resetRim();
    send("reset");
};
byId("about").onclick = () => byId("info").showModal();
byId("close").onclick = () => byId("info").close();
function failed(message) {
    byId("status").textContent = "Stopped";
    byId("title").textContent = "Emulator error";
    byId("subtitle").textContent = String(message).split("\n")[0];
    byId("guide").textContent =
        "Open the downloaded HTML in a browser with JavaScript, WebAssembly and web workers enabled.";
    byId("reset").onclick = () => location.reload();
    console.error(message);
}
try {
    const url = "data:text/javascript;base64," + byId("engine").textContent.trim();
    worker = new Worker(url, { type: "module" });
    worker.onerror = (e) => failed(e.message || "Could not start the worker");
    worker.onmessage = ({ data }) => {
        if (data.error) {
            failed(data.error);
            return;
        }
        paint(data.pixels);
        page = data.state.split(" ")[1];
        byId("power").textContent = page === "Dark" ? "Wake" : "Screen off";
        describe(data.state, data.heap, data.lines, data.switches);
        document.body.dataset.state = data.state;
        byId("status").textContent = "Running offline";
        document.body.dataset.busy = "false";
        busy = false;
        dispatch();
    };
    const wasm = decode("wasm"),
        firmware = decode("firmware");
    worker.postMessage({ wasm, image: firmware }, [wasm.buffer, firmware.buffer]);
} catch (error) {
    failed(error);
}
