/* global paintPanel */
/* exported bindDial, byId, canvas, context, decode, paint */

const byId = (id) => document.getElementById(id);
const dial = byId("dial"),
    canvas = byId("screen");
const context = canvas.getContext("2d", { alpha: false });
const image = context.createImageData(canvas.width, canvas.height);

function paint(bytes) {
    paintPanel(context, image, bytes);
}

function decode(id) {
    const binary = atob(byId(id).textContent);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return bytes;
}

// Shared physical controls for both the RAM fixture and the board emulator.
// The host chooses how to deliver each pointer event and signed detent.
function bindDial({ pointer, rotate, drag = () => true, enabled = () => true }) {
    let angle = 0;
    function turn(steps) {
        if (!enabled()) return;
        angle += steps * 6;
        byId("rim").style.transform = "rotate(" + angle + "deg)";
        rotate(steps);
    }

    function point(e) {
        const rect = canvas.getBoundingClientRect();
        const x = Math.floor(((e.clientX - rect.left) * canvas.width) / rect.width);
        const y = Math.floor(((e.clientY - rect.top) * canvas.height) / rect.height);
        const angle = Math.hypot(x - 233, y - 233) >= 233 ? Math.atan2(y - 233, x - 233) : null;
        return { x, y, angle };
    }

    let contact;
    function dragScreen(p, final = false) {
        if (!contact.drag || (p.x === contact.x && p.y === contact.y)) return;
        // Sample at the emulated touch controller's cadence. Always deliver the
        // last position before release, even if a quick flick crossed the rim.
        const now = performance.now();
        if (!final && now < contact.nextSample) return;
        contact.nextSample = now + 50;
        contact.x = p.x;
        contact.y = p.y;
        pointer("down", p.x, p.y);
    }
    dial.onpointerdown = (e) => {
        if (!enabled() || contact || e.button !== 0) return;
        const p = point(e);
        dial.setPointerCapture(e.pointerId);
        const rim = p.angle !== null;
        contact = { ...p, rim, id: e.pointerId, drag: drag(), fraction: 0, nextSample: 0 };
        if (!rim) pointer("down", p.x, p.y);
    };
    dial.onpointermove = (e) => {
        if (contact?.id !== e.pointerId) return;
        const p = point(e);
        if (contact.rim) {
            if (p.angle === null || contact.angle === null) {
                contact.angle = p.angle;
                contact.fraction = 0;
                return;
            }
            const da = p.angle - contact.angle;
            contact.angle = p.angle;
            contact.fraction += (Math.atan2(Math.sin(da), Math.cos(da)) * 30) / Math.PI;
            const steps = Math.trunc(contact.fraction);
            contact.fraction -= steps;
            if (steps) turn(steps);
        } else dragScreen(p);
    };
    dial.onpointercancel = (e) => {
        if (contact?.id !== e.pointerId) return;
        if (!contact.rim) pointer("cancel");
        contact = null;
    };
    dial.onpointerup = (e) => {
        if (contact?.id !== e.pointerId) return;
        const p = point(e);
        if (!contact.rim) {
            dragScreen(p, true);
            pointer("up", p.x, p.y);
        }
        contact = null;
    };
    dial.addEventListener(
        "wheel",
        (e) => {
            if (e.ctrlKey || !e.deltaY) return;
            e.preventDefault();
            turn(-Math.sign(e.deltaY));
        },
        { passive: false },
    );
    document.onkeydown = (e) => {
        if (
            byId("info").open ||
            e.target === byId("events") ||
            e.target.matches("select, input, textarea") ||
            e.ctrlKey ||
            e.altKey ||
            e.metaKey
        )
            return;
        if (e.key === "ArrowUp") turn(1);
        else if (e.key === "ArrowDown") turn(-1);
        else if (e.code === "Space" && e.target.tagName !== "BUTTON") {
            if (!e.repeat && enabled()) pointer("tap", 233, 233);
        } else return;
        e.preventDefault();
    };

    function resetRim() {
        angle = 0;
        contact = null;
        byId("rim").style.transform = "";
    }
    return { turn, resetRim };
}
