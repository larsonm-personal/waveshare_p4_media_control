/* exported deviceChoice */

"use strict";

// Announced names and addresses are untrusted text. Choosing one fills
// the relevant form, never submits credentials or saves settings.
function deviceChoice(item, select, reason = "") {
    const node = document.createElement("button");
    node.type = "button";
    node.textContent = item.name;
    const address = document.createElement("small");
    address.textContent = item.origin || item.host;
    const badge = document.createElement("span");
    badge.className = "match";
    badge.textContent = reason || (item.saved ? "Saved address" : "Not saved");
    node.append(address, badge);
    node.disabled = Boolean(reason);
    node.onclick = select;
    return node;
}
