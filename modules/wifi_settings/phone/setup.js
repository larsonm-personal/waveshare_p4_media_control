"use strict";

const element = (id) => document.getElementById(id);
const pass = element("password");
const send = element("review");
const check = element("check");
const message = element("message");
// Only a random correlation tag survives a reload in this tab. A phone
// that disables storage can still check a lost reply on the same page.
const requestKey = "puck-wifi-request";
let request = "";
try {
    request = sessionStorage.getItem(requestKey) || "";
} catch {
    // Session storage is optional.
}
function remember(tag) {
    request = tag;
    try {
        if (tag) sessionStorage.setItem(requestKey, tag);
        else sessionStorage.removeItem(requestKey);
    } catch {
        // The current page still has the tag.
    }
}
function conceal() {
    pass.value = "";
    pass.type = "password";
    element("reveal").checked = false;
}
element("reveal").onchange = (event) => {
    pass.type = event.target.checked ? "text" : "password";
};
window.addEventListener("pagehide", conceal);

async function submit(form) {
    if (send.disabled && check.disabled) return;
    const guard = new AbortController();
    const timer = setTimeout(() => guard.abort(), 9000);
    send.disabled = check.disabled = true;
    message.textContent = "Checking with the puck...";
    try {
        const options = {
            headers: { "X-Puck": "1" },
            signal: guard.signal,
            cache: "no-store",
            credentials: "same-origin",
        };
        if (form) {
            remember(
                Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) =>
                    b.toString(16).padStart(2, "0"),
                ).join(""),
            );
            options.method = "POST";
            options.headers["Content-Type"] = "application/json";
            options.body = JSON.stringify(form);
        }
        if (request) options.headers["X-Puck-Request"] = request;
        const result = await fetch("/api/wifi", options);
        const data = await result.json();
        if (!result.ok) {
            message.textContent = data.error || "Check the network details.";
            check.hidden = result.status !== 409;
            send.disabled = !check.hidden;
            return;
        }
        if (!data.code) {
            remember("");
            message.textContent = "";
            check.hidden = true;
            send.disabled = false;
            return;
        }
        element("entry").hidden = true;
        element("approval").hidden = false;
        // A status response never echoes the network settings.
        element("selected").textContent = form
            ? form.ssid
            : "Check the Wi-Fi name and time server on the puck before approving.";
        element("code").textContent = data.code;
        message.textContent = "";
        check.hidden = true;
    } catch {
        message.textContent = "No reply. Check the puck before trying again.";
        check.hidden = false;
    } finally {
        clearTimeout(timer);
        check.disabled = false;
    }
}
element("network").onsubmit = async (event) => {
    event.preventDefault();
    if (send.disabled) return;
    const form = {
        ssid: element("ssid").value,
        password: pass.value,
        time_server: element("clock").value.trim(),
    };
    conceal();
    await submit(form);
};
check.onclick = () => submit();
submit();
