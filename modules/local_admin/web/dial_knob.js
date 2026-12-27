/* exported dialKnob */

// The ring surrounds the SVG. Only a press starting on the ring turns it.
// Match the simulator's encoder, with 60 signed steps per revolution.
function dialKnob(dial, onStep, onGrab) {
    const rim = dial.querySelector(".dialRim");
    const screen = dial.querySelector("svg");
    let drag,
        scrollable = false,
        degrees = 0;
    function rotate(delta) {
        const before = Math.round(degrees / 6);
        degrees += delta;
        rim.style.setProperty("--rotation", degrees + "deg");
        const steps = Math.round(degrees / 6) - before;
        if (steps) onStep(steps, "turn");
    }
    function angle(event) {
        const rect = dial.getBoundingClientRect();
        const x = event.clientX - rect.left - rect.width / 2;
        const y = event.clientY - rect.top - rect.height / 2;
        // Re-anchor after a shortcut through the hub. The angle there is ambiguous.
        return Math.hypot(x, y) < rect.width / 5 ? null : Math.atan2(y, x);
    }
    function stop() {
        drag = undefined;
        rim.classList.remove("turning");
    }
    rim.onpointerdown = (event) => {
        if (drag || !event.isPrimary || event.button !== 0) return;
        rim.setPointerCapture(event.pointerId);
        drag = { id: event.pointerId, previous: angle(event) };
        rim.classList.add("turning");
        onGrab();
    };
    function move(event) {
        const current = angle(event),
            previous = drag.previous;
        drag.previous = current;
        if (previous === null || current === null) return;
        // Add the shortest signed arc, including across the -pi / +pi seam.
        const delta = current - previous;
        rotate((Math.atan2(Math.sin(delta), Math.cos(delta)) * 180) / Math.PI);
    }
    rim.onpointermove = (event) => {
        if (drag?.id !== event.pointerId) return;
        for (const sample of event.getCoalescedEvents?.() || []) move(sample);
        move(event);
    };
    rim.onpointerup = (event) => {
        if (drag?.id !== event.pointerId) return;
        move(event);
        stop();
    };
    rim.onlostpointercapture = rim.onpointercancel = (event) => {
        if (drag?.id === event.pointerId) stop();
    };
    // A wheel sequence can keep its original event target after the pointer
    // crosses the bezel. Hit-test both circles in viewport coordinates.
    function inside(node, event) {
        const { left, top, width, height } = node.getBoundingClientRect();
        const x = (event.clientX - left) / width - 0.5;
        const y = (event.clientY - top) / height - 0.5;
        return x * x + y * y <= 0.25;
    }
    dial.addEventListener(
        "wheel",
        (event) => {
            if (rim.hidden || event.ctrlKey || !event.deltaY || !inside(dial, event)) return;
            event.preventDefault();
            event.stopPropagation();
            if (drag) return;
            const steps = -Math.sign(event.deltaY);
            if (scrollable && inside(screen, event)) {
                onStep(steps, "scroll");
                return;
            }
            rotate(steps * 6);
        },
        { passive: false },
    );
    rim.onkeydown = (event) => {
        const step = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[event.key];
        if (!step) return;
        event.preventDefault();
        event.stopPropagation();
        rotate(step * 6);
    };
    return {
        get dragging() {
            return Boolean(drag);
        },
        stop,
        enable(active, canScroll = false) {
            scrollable = canScroll;
            rim.hidden = !active;
            if (!active) {
                stop();
                degrees = 0;
                rim.style.removeProperty("--rotation");
            }
        },
    };
}
