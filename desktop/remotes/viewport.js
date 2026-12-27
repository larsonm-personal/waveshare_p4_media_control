/* exported remoteViewport */
"use strict";

// Keep movement local. The owner gets the original SVG point only on a
// release inside the pressed key, never a button id inferred by the browser.
function remoteViewport(scroll, face, thumb, zoomButton, { press, cancel, release }) {
    const fingers = new Map();
    const tolerance = 9;
    let scale = 1;
    let origin, key;

    function updateThumb() {
        const { clientHeight, scrollHeight, scrollTop } = scroll;
        thumb.hidden = scrollHeight <= clientHeight;
        if (thumb.hidden) return;
        const ratio = clientHeight / scrollHeight;
        thumb.style.height = clientHeight * ratio + "px";
        thumb.style.transform = "translateY(" + scrollTop * ratio + "px)";
    }

    scroll.onscroll = updateThumb;
    new ResizeObserver(updateThumb).observe(scroll);

    // Describe a view by the picture point under an anchor. Use the original
    // span for the entire pinch so rounding and edge clamping never accumulate.
    function anchor(x, y) {
        return { left: (scroll.scrollLeft + x) / scale, top: (scroll.scrollTop + y) / scale };
    }

    function zoomTo(zoom) {
        scale = Math.max(1, Math.min(zoom, 2));
        face.style.width = scale * 100 + "%";
        const label = scale === 1 ? "Fit" : Number(scale.toFixed(1)) + "x";
        zoomButton.textContent = label;
        zoomButton.title = scale < 1.5 ? "Zoom to 1.5x" : scale < 2 ? "Zoom to 2x" : "Fit to width";
        zoomButton.setAttribute("aria-label", label + ". " + zoomButton.title);
    }

    function place(point, x, y, zoom) {
        if (zoom !== scale) zoomTo(zoom);
        scroll.scrollLeft = point.left * scale - x;
        scroll.scrollTop = point.top * scale - y;
        updateThumb();
    }

    function disarm() {
        if (key) cancel();
        key = null;
    }

    function reset() {
        disarm();
        fingers.clear();
    }

    zoomButton.onclick = () => {
        reset();
        const x = scroll.clientWidth / 2,
            y = scroll.clientHeight / 2;
        place(anchor(x, y), x, y, scale < 1.5 ? 1.5 : scale < 2 ? 2 : 1);
    };

    function gesture() {
        const [a, b = a] = fingers.values();
        const bounds = scroll.getBoundingClientRect();
        return {
            x: (a.clientX + b.clientX) / 2 - bounds.left,
            y: (a.clientY + b.clientY) / 2 - bounds.top,
            span: Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY),
        };
    }

    function start() {
        const { x, y, span } = gesture();
        origin = { x, y, span, scale, point: anchor(x, y) };
    }

    scroll.onpointerdown = (event) => {
        if (event.button !== 0) return;
        event.preventDefault();
        scroll.setPointerCapture(event.pointerId);
        fingers.set(event.pointerId, event);
        start();
        if (fingers.size === 1 && event.isPrimary) {
            key = event.target.closest("polygon.key");
            if (key) press(key);
        }
    };

    scroll.onpointermove = (event) => {
        if (!fingers.has(event.pointerId)) return;
        fingers.set(event.pointerId, event);
        const { x, y, span } = gesture();
        if (key && Math.hypot(x - origin.x, y - origin.y) <= tolerance) return;
        disarm();
        place(origin.point, x, y, origin.span ? (origin.scale * span) / origin.span : origin.scale);
    };

    scroll.onpointerup = (event) => {
        if (!fingers.has(event.pointerId)) return;
        fingers.set(event.pointerId, event);
        const { x, y } = gesture();
        fingers.delete(event.pointerId);
        if (fingers.size) start();
        if (!key) return;
        if (
            Math.hypot(x - origin.x, y - origin.y) > tolerance ||
            document.elementFromPoint(event.clientX, event.clientY) !== key
        ) {
            disarm();
            return;
        }
        key = null;
        release(new DOMPoint(event.clientX, event.clientY).matrixTransform(face.getScreenCTM().inverse()));
    };

    // Also disarm when a second contact starts outside the picture.
    window.addEventListener("pointerdown", disarm, true);
    window.addEventListener("blur", reset);
    scroll.onwheel = scroll.onkeydown = disarm;
    scroll.oncontextmenu = (event) => event.preventDefault();
    scroll.onpointercancel = scroll.onlostpointercapture = (event) => {
        if (fingers.has(event.pointerId)) reset();
    };

    return {
        reset,
        save() {
            const width = scroll.clientWidth;
            return { scale, left: scroll.scrollLeft / width, top: scroll.scrollTop / width };
        },
        restore(view = { scale: 1, left: 0, top: 0 }) {
            reset();
            const width = scroll.clientWidth;
            zoomTo(view.scale);
            scroll.scrollLeft = view.left * width;
            scroll.scrollTop = view.top * width;
            updateThumb();
        },
    };
}
