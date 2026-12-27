/* exported remoteViewport */
"use strict";

// Keep movement local. The owner gets the original SVG point only on a
// release inside the pressed key, never a button id inferred by the browser.
function remoteViewport(scroll, face, thumb, zoomButton, { press, cancel, release, changed }) {
    const fingers = new Map();
    const tolerance = 9;
    let scale = 1;
    let origin, key, nativePan;
    let lastScroll = -Infinity;
    let lastView, area;
    let screenWidth, screenHeight, ratio, left, top;

    // Save the artwork point at the center, independent of screen dimensions.
    function save() {
        const point = anchor(screenWidth / 2, screenHeight / 2);
        // Touch overscroll can temporarily put the center past an edge.
        const fraction = (value, size) => Math.max(0, Math.min(1, value / size));
        return { scale, x: fraction(point.x, area.width), y: fraction(point.y, area.height) };
    }

    function capture() {
        if (!scroll.clientWidth || !scroll.clientHeight) return;
        const view = save();
        if (view.scale === lastView?.scale && view.x === lastView.x && view.y === lastView.y) return;
        lastView = view;
        changed(view);
    }

    function updateThumb() {
        const { clientHeight, scrollHeight, scrollTop } = scroll;
        thumb.hidden = scrollHeight <= clientHeight;
        if (thumb.hidden) return;
        const visible = clientHeight / scrollHeight;
        thumb.style.height = clientHeight * visible + "px";
        thumb.style.transform = "translateY(" + scrollTop * visible + "px)";
    }

    scroll.onscroll = (event) => {
        lastScroll = event.timeStamp;
        disarm();
        updateThumb();
        capture();
    };
    new ResizeObserver(() => {
        const { clientWidth, clientHeight } = scroll;
        if (!area || !clientWidth || !clientHeight) return;
        if (screenWidth !== clientWidth || screenHeight !== clientHeight) restore(lastView);
    }).observe(scroll);

    // Describe a view by the picture point under an anchor. Use the original
    // span for the entire pinch so rounding and edge clamping never accumulate.
    function anchor(x, y) {
        return { x: left + (scroll.scrollLeft + x) / ratio, y: top + (scroll.scrollTop + y) / ratio };
    }

    function zoomTo(zoom) {
        scale = Math.max(1, Math.min(zoom, 2));
        // Crop the SVG itself so native touch scrolling and momentum stop at
        // the keys. Keep taps, pinch anchors and saved centers in artwork units.
        screenWidth = scroll.clientWidth;
        screenHeight = scroll.clientHeight;
        ratio = (screenWidth * scale) / area.width;
        const width = Math.max(screenWidth / ratio, area.right - area.left);
        const height = Math.max(screenHeight / ratio, area.bottom - area.top);
        left = Math.min(area.left, Math.max(area.right - width, (area.width - width) / 2));
        top = (area.top + area.bottom - height) / 2;
        face.setAttribute("viewBox", [left, top, width, height].join(" "));
        face.style.width = width * ratio + "px";
        face.style.height = height * ratio + "px";

        const label = scale === 1 ? "Fit" : Number(scale.toFixed(1)) + "x";
        zoomButton.textContent = label;
        zoomButton.title = scale < 1.5 ? "Zoom to 1.5x" : scale < 2 ? "Zoom to 2x" : "Fit to width";
        zoomButton.setAttribute("aria-label", label + ". " + zoomButton.title);
    }

    function place(point, x, y, zoom) {
        if (zoom !== scale) zoomTo(zoom);
        scroll.scrollLeft = (point.x - left) * ratio - x;
        scroll.scrollTop = (point.y - top) * ratio - y;
        updateThumb();
        capture();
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
        // The browser handles one-finger scrolling and momentum. Keep pinch
        // zoom, the remaining finger after a pinch and mouse drags local.
        nativePan = event.pointerType === "touch" && fingers.size === 1;
        start();
        // Browsers can stop momentum just before delivering pointerdown.
        // Give the picture a moment to settle before arming a new key.
        if (nativePan && event.timeStamp - lastScroll < 100) return;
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
        if (nativePan) return;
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

    function restore(view, bounds = area) {
        reset();
        area = bounds;
        zoomTo(view?.scale ?? 1);
        scroll.scrollLeft = view ? (view.x * area.width - left) * ratio - screenWidth / 2 : 0;
        scroll.scrollTop = view ? (view.y * area.height - top) * ratio - screenHeight / 2 : 0;
        // Restoring the nearest reachable point can fire a later scroll event.
        lastView = save();
        updateThumb();
    }

    return { reset, save, capture, restore };
}
