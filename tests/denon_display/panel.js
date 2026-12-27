/* global byId, send */
/* exported describe */

document.title = "Denon | P4 emulator";
byId("tag").textContent = "Denon  /  Read only";
byId("hint").textContent = "Try a delay";
// Keep the optional diagnostic below the normal controls.
document.querySelector("aside").append(byId("memory"));
const requests = document.querySelectorAll("[data-request]");
for (const button of requests) button.onclick = () => send(button.dataset.request);
byId("hold").onclick = () => send(byId("hold").getAttribute("aria-pressed") === "true" ? "release" : "hold");
byId("expire").onclick = () => send("expire");

function describe(state, heap) {
    if (heap) {
        const kib = (bytes) => (bytes / 1024).toFixed(1) + " KiB";
        byId("memory").hidden = false;
        byId("free").textContent = kib(heap.free) + " free";
        byId("low").textContent = kib(heap.low);
        byId("largest").textContent = kib(heap.largest);
    }
    const [, view, source, db, power, mute, , job] = state.split(" ");
    const waiting = job === "Pending";
    const live = power === "On";
    const offline = power === "Offline" || power === "Expired";
    const label = { BD: "Blu-ray", MPLAY: "Media player" };
    byId("title").textContent = live ? label[source] : offline ? "No reading" : "Standby";
    byId("subtitle").textContent = live
        ? [source, db + " dB", mute].join("  |  ")
        : offline
          ? "Power, input and level unknown"
          : "Main zone is off";
    const status = byId("linkState");
    status.textContent = waiting ? "Reply held" : offline ? power : "Connected";
    status.dataset.wait = waiting || offline;
    const active = { BD: "disc", MPLAY: "player" }[source] || (power === "Standby" ? "standby" : "");
    for (const button of requests) {
        button.disabled = waiting;
        if (button.closest(".samples"))
            button.setAttribute("aria-pressed", String(button.dataset.request === active));
    }
    byId("hold").textContent = waiting ? "Release" : "Hold reply";
    byId("hold").setAttribute("aria-pressed", String(waiting));
    byId("expire").disabled = offline;
    byId("hold").disabled = !waiting && offline;
    byId("hint").textContent = waiting ? "While waiting" : offline ? "Reconnect" : "Try a delay";
    byId("guide").textContent =
        view === "Dark"
            ? "Tap the dial to wake the screen. Your first tap only wakes it."
            : waiting && power === "Expired"
              ? "Release the late reply. The dial will ignore it until a new sample arrives."
              : waiting && view === "Settings"
                ? "Scroll with the wheel or drag the list. Release the reply to update the receiver without leaving Settings."
                : waiting
                  ? "Open Settings on the dial. Release the reply for a muted player, or expire the reading first."
                  : offline
                    ? "Choose Blu-ray or Media player for a fresh reading. A lost connection leaves power unknown."
                    : "Hold a reply and open Settings on the dial. Try scrolling while the receiver waits. The samples run on the emulated P4.";
}
