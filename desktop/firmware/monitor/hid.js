/* global byId, bindKeyboard */
/* exported bindHid */

// These buttons stand in for a peer or a broken link. Only the P4 decides
// which device is paired and whether a media report can leave the puck.
function bindHid(writeLine) {
    const panel = byId("hid");
    const keyboard = bindKeyboard(writeLine);
    const mode = byId("navigationMode");
    mode.onchange = () => writeLine(mode.value);
    let guide = "";
    const buttons = {};
    for (const button of panel.querySelectorAll("[data-event]")) {
        buttons[button.dataset.event] = button;
        button.onclick = () => writeLine(button.dataset.event);
    }
    function line(text) {
        if (text.startsWith("KBD ")) {
            keyboard.line(text);
            return true;
        }
        if (!text.startsWith("HID ")) return false;
        const [flags, peer, code, target, status, note, navigation] = text.slice(4).split("|");
        const state = new Set(flags.split(" "));
        const lan = state.has("online"),
            setup = state.has("setup");
        const request = state.has("request"),
            test = state.has("test"),
            held = state.has("held");
        const clickerOn = state.has("clicker-on");
        byId("requests").hidden = !request;
        byId("reports").hidden = !test;
        byId("links").hidden = setup;
        byId("peerCode").hidden = !code;
        byId("peerCode").textContent = peer + "   " + code;
        const following = lan && !state.has("receiver-off");
        const directShield = !following && state.has("shield-keys");
        byId("peerStatus").textContent = setup || directShield ? status : "Media | " + target;
        byId("peerNote").textContent = request
            ? peer + " found Media Puck"
            : directShield
              ? "Navigation only"
              : note;
        buttons.receiver.textContent = state.has("receiver-off") ? "Restore Denon" : "Drop Denon";
        buttons.receiver.disabled = !lan;
        buttons.handheld.disabled = !lan;
        buttons.keypad.disabled = !following || navigation === "Local menu";
        byId("keyDestination").textContent = navigation;
        buttons.tap.disabled = !clickerOn || held;
        buttons.hold.disabled = !clickerOn;
        buttons.hold.textContent = held ? "Release" : "Hold key";
        buttons.clicker.disabled = !state.has("clicker");
        buttons.clicker.textContent = clickerOn ? "Drop clicker" : "Link clicker";
        buttons.player.disabled = !state.has("player");
        buttons.player.textContent =
            (state.has("player-on") ? "Drop " : "Link ") + (state.has("shield-link") ? "Shield" : "player");
        buttons.lan.textContent = lan ? "Drop LAN" : "Restore LAN";
        buttons.lan.dataset.offline = String(!lan);
        if (code)
            guide = "Compare the number on the simulated player with the dial. A mismatch cancels pairing.";
        else if (request) guide = "Choose the puck on the simulated player or try a mismatched code.";
        else if (test) guide = "Press a simulated clicker button. The first press only sets the binding.";
        else if (setup)
            guide = "Choose a device on the dial to pair it or manage its link. All devices are simulated.";
        else if (directShield)
            guide = "Direct Shield control. Tap Done to stop. Volume and playback are unavailable.";
        else if (held)
            guide = "Release the clicker before sending another key. Try dropping a link while holding it.";
        else if (!following && target === "Phone")
            guide = "Only media keys go to the phone. Exit remote to stop. Playback and volume are unknown.";
        else if (!following)
            guide = "Choose a paired remote on the dial. Direct control stops when the receiver returns.";
        else if (state.has("shield-keys") && navigation !== "Off")
            guide = "Shield uses Bluetooth. Hold an arrow to repeat. Drop Denon to try direct control.";
        else if (target === "None") guide = "Open Scenes, then Settings to manage Bluetooth.";
        else guide = "Tap the center to play or pause. Open Scenes, then Settings to manage Bluetooth.";
        return false;
    }
    return {
        line,
        get guide() {
            return guide || "Starting simulated peers...";
        },
        enable(ready) {
            keyboard.enable(ready);
            panel.disabled = !ready;
        },
        reset() {
            keyboard.reset();
            mode.value = "follow";
            byId("keyDestination").textContent = "Waiting for the puck";
            panel.disabled = true;
            guide = "";
            for (const id of ["requests", "reports", "links", "peerCode"]) byId(id).hidden = true;
            byId("peerCode").textContent = "";
            byId("peerStatus").textContent = "Simulated peers";
            byId("peerNote").textContent = "Waiting for the puck";
        },
    };
}
