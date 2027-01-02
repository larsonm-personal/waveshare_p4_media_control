import { evening } from "./evening.mjs";

// Manual navigation only. Never send an action, infer a pass from the
// simulated rack, or read authentication details from the phone.
const { document } = globalThis;
const back = document.getElementById("tourBack");
const next = document.getElementById("tourNext");
let index = 0;
function show(i) {
    index = i;
    const [, title, instruction, check] = evening[i];
    document.getElementById("tourCount").textContent = i + 1 + " / " + evening.length;
    document.getElementById("tourTitle").textContent = title;
    document.getElementById("tourAction").textContent = instruction;
    document.getElementById("tourCheck").textContent = check;
    back.disabled = i === 0;
    next.textContent = i === evening.length - 1 ? "First step" : "Next step";
}
back.onclick = () => show(index - 1);
next.onclick = () => show((index + 1) % evening.length);
show(0);
