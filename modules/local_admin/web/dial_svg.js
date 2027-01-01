/* global dialKnob */
/* exported dialPreview */

// Move one SVG group for either a list or a remote. The scrollbar follows
// continuously, independent of the panel's pixel rounding.
function dialViewport(layer, x, y, [minX, maxX, minY, maxY, step]) {
    return {
        x,
        y,
        step,
        shift(from, dx, dy) {
            return {
                x: Math.max(minX, Math.min(maxX, from.x + dx)),
                y: Math.max(minY, Math.min(maxY, from.y + dy)),
            };
        },
        move(to) {
            const dy = to.y - y;
            layer.setAttribute("transform", "translate(" + (to.x - x) + "," + dy + ")");
            if (this.thumb && minY < maxY)
                this.thumb.setAttribute(
                    "transform",
                    "translate(0," + (-dy * this.travel) / (maxY - minY) + ")",
                );
        },
    };
}

// Keep drawing order and reuse the existing SVG until the layout changes.
// Discard only the tail after a change of primitive or parent. A scroll reply
// can then adjust coordinates without reloading images or recreating labels.
let clipNumber = 0;
function dialRenderer(svg) {
    const clipId = "dialClip" + ++clipNumber;
    const nodes = [];
    let cursor, parent, kind;
    function trim() {
        while (nodes.length > cursor) nodes.pop().el.remove();
    }
    function add(tag, attrs, container = parent) {
        let slot = nodes[cursor];
        if (!slot || slot.kind !== kind || slot.el.localName !== tag || slot.el.parentNode !== container) {
            trim();
            const el = document.createElementNS("http://www.w3.org/2000/svg", tag);
            container.append(el);
            slot = { kind, el };
            nodes.push(slot);
        }
        cursor++;
        const { el } = slot;
        for (const [key, value] of Object.entries(attrs))
            if (el.getAttribute(key) !== String(value)) el.setAttribute(key, value);
        return el;
    }
    const color = (n) => "#" + n.toString(16).padStart(6, "0");
    return (commands) => {
        cursor = 0;
        parent = svg;
        let view, thumb, travel;
        for (const command of commands) {
            const [, x, y, a, b, c, d, e, f] = command;
            kind = command[0];
            if (kind === "box") {
                const style = { fill: color(d), stroke: e < 0 ? "none" : color(e) };
                if (view?.role) style.class = "keyCover";
                if (a === b && a === 2 * c) add("circle", { cx: x + c, cy: y + c, r: c, ...style });
                else add("rect", { x, y, width: a, height: b, rx: c, ...style });
            } else if (kind === "handset") {
                // The room host mounts the installed image and its SVG keys together.
                const picture = add("g", { transform: "translate(0,0)" });
                view = dialViewport(picture, x, y, f);
                view.role = c;
                view.width = a;
                view.art = add("g", { "data-remote": c }, picture);
                add(
                    "polygon",
                    {
                        points: d.map((p) => p.join(",")).join(" "),
                        fill: "none",
                        stroke: color(e),
                        "stroke-width": 4,
                        "stroke-linejoin": "round",
                    },
                    picture,
                );
            } else if (kind === "thumb") {
                travel = c;
                thumb = add("rect", {
                    x,
                    y,
                    width: a,
                    height: b,
                    rx: 2,
                    fill: color(d),
                    transform: "translate(0,0)",
                });
                if (view?.role) {
                    // Reserve the whole strip on the track side, including its border.
                    const left = x < 233;
                    add("rect", {
                        x: left ? 0 : x - 2,
                        y: 0,
                        width: left ? x + a + 2 : 466 - x + 2,
                        height: 466,
                        fill: "transparent",
                        class: "keyCover",
                    });
                }
            } else if (kind === "list") {
                add("rect", { x, y, width: a, height: b }, add("clipPath", { id: clipId }));
                parent = add(
                    "g",
                    { transform: "translate(0,0)" },
                    add("g", { "clip-path": "url(#" + clipId + ")" }),
                );
                view = dialViewport(parent, 0, -c, [0, 0, -d, 0]);
                view.limit = d;
            } else if (kind === "arc") {
                // LVGL measures the outside radius. SVG strokes straddle their path.
                const radius = a - b / 2,
                    sweep = (d - c + 360) % 360;
                const style = { fill: "none", stroke: color(e), "stroke-width": b };
                const point = (angle) => {
                    const radians = (angle * Math.PI) / 180;
                    return x + radius * Math.cos(radians) + " " + (y + radius * Math.sin(radians));
                };
                if (sweep)
                    add("path", {
                        d: `M${point(c)} A${radius} ${radius} 0 ${Number(sweep > 180)} 1 ${point(d)}`,
                        ...style,
                    });
                else if (c !== d) add("circle", { cx: x, cy: y, r: radius, ...style });
            } else if (kind === "text") {
                const text = add("text", {
                    x: x + (e * a) / 2,
                    y,
                    fill: color(d),
                    "text-anchor": ["start", "middle", "end"][e + 1],
                    "dominant-baseline": "central",
                    "font-size": Math.round(c * 0.82),
                    "letter-spacing": f,
                });
                if (text.textContent !== b) text.textContent = b;
            }
        }
        trim();
        if (view) {
            view.thumb = thumb;
            view.travel = travel;
        }
        // Row-at-a-time browsers have a scrollbar but no movable group.
        return { view, scrollable: Boolean(view?.limit ?? thumb) };
    };
}

// A second swipe or several wheel ticks can arrive before the puck replies.
// Cover the remaining distance with ordinary gestures, always starting inside
// the circle. Never send a movement short enough to count as a button tap.
function motionGesture(view, target) {
    let dx = target.x - view.x,
        dy = target.y - view.y;
    if (target.turn && !dx && dy) {
        const steps = -Math.sign(dy) * Math.ceil(Math.abs(dy) / view.step);
        // A wheel tick followed by a rim turn can leave a fractional detent.
        if (view.shift(view, 0, -steps * view.step).y === target.y)
            return { command: "turn " + Math.max(-6, Math.min(6, steps)), more: Math.abs(steps) > 6 };
    }
    const length = Math.hypot(dx, dy);
    if (length > 400) {
        dx = Math.round((dx * 400) / length);
        dy = Math.round((dy * 400) / length);
    }
    if (Math.abs(dx) <= 10 && Math.abs(dy) <= 10) {
        // It is safe to overshoot at a stop. Elsewhere discard sub-tap drift.
        const edgeX = Math.sign(dx) * 11,
            edgeY = Math.sign(dy) * 11;
        if (dy && view.shift(view, 0, edgeY).y === target.y) dy = edgeY;
        else if (dx && view.shift(view, edgeX, 0).x === target.x) dx = edgeX;
        else return null;
    }
    const x = 233 - Math.trunc(dx / 2),
        y = 233 - Math.trunc(dy / 2);
    return { command: "touch " + [x, y, x + dx, y + dy].join(" "), more: length > 400 };
}

// Saved pages scroll through pre-rendered windows. Live input needs a local grant.
function dialPreview(root, sendInput, now = () => performance.now()) {
    root.innerHTML = `<div class="pageTabs" role="group" aria-label="Preview page"></div>
        <div class="dialKnob">
            <div class="dialRim" role="group" aria-label="Turn knob with arrow keys, wheel or drag" tabindex="0" hidden></div>
            <svg viewBox="0 0 466 466" role="img" aria-label="Dial preview"></svg>
        </div>
        <output hidden></output>
        <p role="status">Saved layout | Read-only preview</p>`;
    const svg = root.querySelector("svg"),
        tabs = root.querySelector(".pageTabs");
    const position = root.querySelector("output"),
        caption = root.querySelector("p");
    const guide =
        root.dataset?.hint || "Swipe or scroll a list. Drag the rim to turn the knob, or scroll over it.";
    const render = dialRenderer(svg);
    let frames,
        index,
        version,
        contact,
        view,
        pan,
        busy,
        sentVersion,
        restoreGuide,
        nextTag,
        pending = 0,
        pendingKind,
        lastStep;
    const knob = dialKnob(root.querySelector(".dialKnob"), step, () => {
        if (contact) resetDrag();
    });
    function paint(commands, active) {
        const previous = view;
        const rendered = render(commands);
        view = rendered.view;
        if (
            (pan || contact?.moving) &&
            (!active ||
                !view ||
                view.role !== previous.role ||
                view.width !== previous.width ||
                view.limit !== previous.limit)
        ) {
            pan = undefined;
            resetDrag();
        }
        knob.enable(active, rendered.scrollable);
        if (pan || contact?.preview) previewPan();
    }
    function previewPan() {
        view?.move(contact?.preview ?? pan ?? view);
    }
    function panTo(to, turn = false, gesture) {
        // Keep one destination. Original coordinates only apply to their original frame.
        clearPress();
        pan = { ...to, turn, gesture };
        lastStep = now();
        previewPan();
        flush();
    }
    function step(steps, kind) {
        if (contact || busy === "touch" || (busy === "key" && !view?.role)) return;
        if (frames) {
            show(index - steps / 3);
            return;
        }
        if (!version) return;
        // Crossing the rim must never convert queued swipes into knob turns.
        if (!view?.role && kind !== pendingKind) {
            pending = 0;
            if (pan) {
                pan = undefined;
                previewPan();
            }
        }
        pendingKind = kind;
        if (view?.role || (view && kind === "scroll")) {
            const from = pan ?? view;
            const turn = kind === "turn";
            const wheelStep = view.role ? 40 : 20;
            const to = view.shift(from, 0, steps * (turn ? -view.step : wheelStep));
            if (to.y !== from.y) panTo(to, turn);
            return;
        }
        pending += steps;
        lastStep = now();
        flush();
    }
    function cancelSteps() {
        pending = 0;
        if (pan || contact?.moving) {
            pan = undefined;
            resetDrag();
        }
        nextTag = undefined;
        knob.stop();
    }
    function swipe(dy) {
        const start = 233 - Math.trunc(dy / 2);
        return "touch 233 " + start + " 233 " + (start + dy);
    }
    function flush() {
        if (busy || !version || (!pan && !pending)) return;
        // Only relative turns expire. A pan is the one previewed destination,
        // still validated against the acknowledged version and viewport.
        if (!pan && now() - lastStep > 1200) {
            cancelSteps();
            return;
        }
        if (pan) {
            const move = pan.gesture ? { command: pan.gesture } : !pan.sent && motionGesture(view, pan);
            if (!move) {
                pan = undefined;
                previewPan();
                return;
            }
            pan.gesture = undefined;
            pan.sent = !move.more;
            sendMotion(move.command);
            return;
        }
        const steps = Math.max(-6, Math.min(6, pending));
        pending -= steps;
        sendMotion(pendingKind === "scroll" ? swipe(steps * 40) : "turn " + steps);
    }
    function sendMotion(command) {
        busy = "motion";
        sentVersion = version;
        sendInput(version, command);
    }
    // A new frame can arrive either side of its POST reply. Continue only when
    // the displayed version matches the one produced by our own input.
    function resume() {
        if (!nextTag) return;
        // A key can leave the frame unchanged. Its queued pan still has to run.
        const moved = busy === "motion";
        busy = undefined;
        if (nextTag !== version) {
            cancelSteps();
            caption.textContent = "Dial changed. Try again.";
            return;
        }
        nextTag = undefined;
        if (moved && pan && version === sentVersion) pan.sent = true;
        flush();
    }
    function point(event, box) {
        // A captured swipe may finish entirely outside the dial.
        const pixel = (n, size) => Math.max(0, Math.min(465, Math.floor((n * 466) / size)));
        return [pixel(event.clientX - box.left, box.width), pixel(event.clientY - box.top, box.height)];
    }
    // The browser identifies the visible key. Only firmware decides what to send.
    let pressed, pulse;
    function clearPress() {
        clearTimeout(pulse);
        pressed?.classList.remove("pressed");
        pressed = undefined;
    }
    function releasePress() {
        if (!pressed) return;
        clearTimeout(pulse);
        pulse = setTimeout(clearPress, 200);
    }
    function resetDrag() {
        if (contact) clearPress();
        contact = undefined;
        previewPan();
    }
    svg.onpointerdown = (event) => {
        if (contact && contact.id !== event.pointerId) {
            resetDrag();
            return;
        }
        if (knob.dragging || contact || event.button !== 0 || !event.isPrimary) return;
        if (!version && (!frames || !view?.limit)) return;
        const box = svg.getBoundingClientRect();
        clearPress();
        if (view?.role && version) {
            pressed = event.target.closest("polygon.key");
            pressed?.classList.add("pressed");
        }
        // While a key is in flight, allow local scrolling but never queue a tap.
        if (busy && !pan && busy !== "key") {
            releasePress();
            return;
        }
        svg.setPointerCapture(event.pointerId);
        contact = {
            id: event.pointerId,
            at: version,
            box,
            start: point(event, box),
            drag: false,
            origin: pan ?? view,
            moving: Boolean(busy || pan),
        };
    };
    svg.onpointermove = (event) => {
        if (contact?.id !== event.pointerId) return;
        const [x, y] = point(event, contact.box);
        const [sx, sy] = contact.start;
        if (Math.abs(sx - x) > 10 || Math.abs(sy - y) > 10) contact.drag = true;
        if (contact.drag && view) {
            if (pressed) clearPress();
            contact.preview = view.shift(contact.origin, x - sx, y - sy);
            previewPan();
        }
    };
    svg.onlostpointercapture = svg.onpointercancel = (event) => {
        if (contact?.id === event.pointerId) resetDrag();
    };
    svg.onpointerup = (event) => {
        if (contact?.id !== event.pointerId) return;
        const { start, at, box, drag, origin, moving } = contact;
        const end = point(event, box),
            dx = end[0] - start[0],
            dy = end[1] - start[1];
        contact = undefined;
        if (version !== at && !moving) {
            resetDrag();
            caption.textContent = "Dial changed. Try again.";
            return;
        }
        if (frames) {
            if (view?.limit) show(((-view.y - dy) * (frames.length - 1)) / view.limit);
            return;
        }
        const gesture = "touch " + [...start, ...end].join(" ");
        if (view && (Math.abs(dx) > 10 || Math.abs(dy) > 10)) {
            clearPress();
            const to = view.shift(origin, dx, dy);
            if ((view.role || Math.abs(dy) > 10) && (to.x !== origin.x || to.y !== origin.y)) {
                pendingKind = "scroll";
                panTo(to, false, moving ? undefined : gesture);
            } else resetDrag();
            return;
        }
        // A drag that doubles back, or a tap on an unconfirmed view, cannot send a key.
        if (moving || (drag && Math.abs(dy) <= 10)) {
            releasePress();
            resetDrag();
            return;
        }
        // A remote key keeps its viewport. Other taps can navigate to another page.
        busy = pressed ? "key" : "touch";
        sentVersion = at;
        caption.textContent = "Sending...";
        sendInput(at, gesture);
    };
    function show(n) {
        index = Math.max(0, Math.min(n, frames.length - 1));
        resetDrag();
        // Each saved window starts on a row boundary. Retain the distance in between.
        position.hidden = frames.length < 2;
        paint(frames[Math.floor(index)], !position.hidden);
        svg.classList.toggle("interactive", Boolean(view?.limit));
        if (view?.limit && !position.hidden) {
            const fraction = index / (frames.length - 1);
            view.y = -Math.round(fraction * view.limit);
            view.move(view);
            position.textContent = "Swipe or turn the rim | " + Math.round(fraction * 100) + "%";
        }
    }
    function notice(message, error = false, duration = 2400) {
        if (!version) return;
        caption.textContent = message;
        caption.classList.toggle("error", error);
        clearTimeout(restoreGuide);
        restoreGuide = setTimeout(() => {
            if (caption.textContent === message) {
                caption.textContent = guide;
                caption.classList.toggle("error", false);
            }
            restoreGuide = undefined;
        }, duration);
    }
    return {
        notice,
        get handset() {
            return view?.role ? view : undefined;
        },
        inputResult(status, tag, message) {
            if (!busy) return;
            const tapped = busy !== "motion";
            if (tapped) releasePress();
            if (busy !== "touch" && status === 204 && tag) {
                nextTag = tag;
                if (version === tag || version !== sentVersion) resume();
                if (!tapped) return;
            } else {
                if (status !== 204 || tag === version) resetDrag();
                busy = undefined;
                cancelSteps();
            }
            if (tapped && status === 204 && message) {
                // Keep the result next to the dial on small screens. A later
                // tap or a page change owns the caption as soon as it starts.
                notice(message);
                return;
            }
            caption.textContent =
                status === 204
                    ? guide
                    : status === 409
                      ? "Dial changed. Try again."
                      : status === 403
                        ? "Use the puck for this action."
                        : "Input unavailable. Check the puck.";
        },
        live(commands, inputVersion, keepNotice = false) {
            tabs.hidden = position.hidden = true;
            const changed = version !== inputVersion;
            version = inputVersion;
            svg.classList.toggle("interactive", Boolean(version));
            if (changed) {
                clearPress();
                if (!busy || busy === "touch") cancelSteps();
                if (!pan && !contact?.moving) resetDrag();
            }
            if ((!busy || busy === "motion") && ((changed && !keepNotice) || !restoreGuide || !version)) {
                caption.textContent = version ? guide : "Live | View only";
                caption.classList.toggle("error", false);
            }
            frames = undefined;
            paint(commands, Boolean(version));
            if (changed) resume();
            root.hidden = false;
        },
        stale() {
            if (!root.hidden) caption.textContent = "Earlier preview | Choose Preview draft to refresh";
        },
        open(pages, draft = false, page) {
            tabs.hidden = false;
            const current = tabs.querySelector('[aria-pressed="true"]')?.textContent;
            const selected = page || current || "Home";
            const row = current === selected ? index : 0;
            caption.textContent = draft
                ? "Unsaved draft | Read-only preview"
                : "Saved layout | Read-only preview";
            tabs.replaceChildren();
            const homes = Object.keys(pages).filter((name) => name.startsWith("Home / "));
            for (const name of [
                "Home",
                ...homes,
                "Favorites",
                "Scenes",
                "Handsets",
                "Viewer",
                "Keypad",
                "Settings",
                "Network",
            ]) {
                if (!pages[name]) continue;
                const button = document.createElement("button");
                button.type = "button";
                button.textContent = name;
                button.onclick = () => {
                    for (const tab of tabs.children) tab.setAttribute("aria-pressed", String(tab === button));
                    frames = pages[name];
                    show(0);
                };
                tabs.append(button);
            }
            const active = [...tabs.children].find((tab) => tab.textContent === selected);
            (active || tabs.firstChild).click();
            if (row) show(row);
            root.hidden = false;
        },
        close() {
            clearPress();
            resetDrag();
            version = view = undefined;
            busy = undefined;
            cancelSteps();
            knob.enable(false);
            svg.classList.remove("interactive");
            root.hidden = true;
            tabs.replaceChildren();
            render([]);
            frames = undefined;
        },
    };
}
