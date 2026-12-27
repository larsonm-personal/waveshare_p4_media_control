/* global dialKnob */
/* exported dialPreview */

// Render the firmware's fitted drawing commands. No page layout or equipment logic here.
let clipNumber = 0;
function renderDial(svg, commands) {
    const frame = document.createDocumentFragment();
    let parent = frame,
        list,
        thumb,
        travel;
    const color = (n) => "#" + n.toString(16).padStart(6, "0");
    function add(tag, attrs, container = parent) {
        const el = document.createElementNS("http://www.w3.org/2000/svg", tag);
        for (const [name, value] of Object.entries(attrs)) el.setAttribute(name, value);
        container.append(el);
        return el;
    }
    for (const [kind, x, y, a, b, c, d, e, f] of commands) {
        if (kind === "box") {
            const style = { fill: color(d), stroke: e < 0 ? "none" : color(e) };
            if (a === b && a === 2 * c) add("circle", { cx: x + c, cy: y + c, r: c, ...style });
            else add("rect", { x, y, width: a, height: b, rx: c, ...style });
        } else if (kind === "thumb") {
            travel = c;
            thumb = add("rect", { x, y, width: a, height: b, rx: 2, fill: color(d) });
        } else if (kind === "list") {
            // The firmware supplies the viewport and all rows, including those just off screen.
            const id = "dialClip" + ++clipNumber;
            add("rect", { x, y, width: a, height: b }, add("clipPath", { id }));
            const rows = add("g", {}, add("g", { "clip-path": "url(#" + id + ")" }));
            parent = rows;
            list = {
                position: c,
                limit: d,
                move(position) {
                    const dy = Math.max(0, Math.min(d, position)) - c;
                    rows.setAttribute("transform", "translate(0," + -dy + ")");
                    if (thumb && d) thumb.setAttribute("transform", "translate(0," + (dy * travel) / d + ")");
                },
            };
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
            text.textContent = b;
        }
    }
    svg.replaceChildren(frame);
    // Row-at-a-time browsers draw a scrollbar without a clipped list.
    return { list, scrollable: Boolean(list ? list.limit : thumb) };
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
    const guide = "Swipe or scroll a list. Drag the rim to turn the knob, or scroll over it.";
    let frames,
        index,
        version,
        contact,
        list,
        busy,
        sentVersion,
        nextTag,
        pending = 0,
        pendingKind,
        scroll,
        lastStep;
    const knob = dialKnob(root.querySelector(".dialKnob"), step, () => {
        if (contact) resetDrag();
    });
    function paint(commands, active) {
        const rendered = renderDial(svg, commands);
        list = rendered.list;
        knob.enable(active, rendered.scrollable);
        if (scroll && active && list?.limit) previewScroll();
    }
    function previewScroll() {
        // Hide the PC framebuffer while the SVG is ahead of the puck.
        svg.classList.add("scrolling");
        list.move(scroll.target);
    }
    function endScroll() {
        if (!scroll) return;
        scroll = undefined;
        resetDrag();
    }
    function step(steps, kind) {
        if (contact || busy === "touch") return;
        if (frames) {
            show(index - steps / 3);
            return;
        }
        if (!version) return;
        // Crossing the rim must never convert queued swipes into knob turns.
        if (kind !== pendingKind) {
            pending = 0;
            endScroll();
        }
        pendingKind = kind;
        if (kind === "scroll" && list) {
            // All rows are already in the SVG. Track one destination, even
            // when the user reverses direction before the first reply.
            const from = scroll?.target ?? list.position;
            const target = Math.max(0, Math.min(list.limit, from - steps * 20));
            if (target === from) return;
            scroll ??= { sent: list.position };
            scroll.target = target;
            previewScroll();
        } else pending += steps;
        lastStep = now();
        flush();
    }
    function cancelSteps() {
        pending = 0;
        endScroll();
        nextTag = undefined;
        knob.stop();
    }
    function swipe(dy) {
        const start = 233 - Math.trunc(dy / 2);
        return "touch 233 " + start + " 233 " + (start + dy);
    }
    function flush() {
        if (busy || !version) return;
        // Acknowledging the last batch ends the preview. Never retry a
        // swipe just because the returned position was rounded or clipped.
        if (scroll && (!list || scroll.target === scroll.sent || scroll.target === list.position))
            endScroll();
        if (!pending && !scroll) return;
        if (now() - lastStep > 1200) {
            cancelSteps();
            return;
        }
        let command;
        if (scroll) {
            const distance = list.position - scroll.target;
            // Keep endpoints inside the dial and clear the 10 px tap threshold
            // even when only a few pixels remain at the edge.
            const dy = Math.sign(distance) * Math.min(400, Math.max(11, Math.abs(distance)));
            scroll.sent = Math.abs(distance) > 400 ? list.position - dy : scroll.target;
            command = swipe(dy);
        } else {
            const steps = Math.max(-6, Math.min(6, pending));
            pending -= steps;
            command = pendingKind === "scroll" ? swipe(steps * 40) : "turn " + steps;
        }
        busy = "wheel";
        sentVersion = version;
        sendInput(version, command);
    }
    // A new frame can arrive either side of its POST reply. Continue only when
    // the displayed version matches the one produced by our own input.
    function resume() {
        if (!nextTag) return;
        busy = undefined;
        if (nextTag !== version) {
            cancelSteps();
            caption.textContent = "Dial changed. Try again.";
            return;
        }
        nextTag = undefined;
        flush();
    }
    function point(event) {
        const box = svg.getBoundingClientRect();
        // A captured swipe can finish over the bezel, or entirely outside the dial.
        const pixel = (n) => Math.max(0, Math.min(465, Math.floor(n * 466)));
        return [pixel((event.clientX - box.left) / box.width), pixel((event.clientY - box.top) / box.height)];
    }
    function resetDrag() {
        contact = undefined;
        list?.move(list.position);
        svg.classList.remove("scrolling");
    }
    svg.onpointerdown = (event) => {
        if (knob.dragging || busy || contact || event.button !== 0 || !event.isPrimary) return;
        if (!version && (!frames || !list?.limit)) return;
        svg.setPointerCapture(event.pointerId);
        contact = { id: event.pointerId, at: version, start: point(event), drag: false };
    };
    svg.onpointermove = (event) => {
        if (contact?.id !== event.pointerId) return;
        const [x, y] = point(event);
        const [sx, sy] = contact.start;
        if (Math.abs(sx - x) > 10 || Math.abs(sy - y) > 10) contact.drag = true;
        if (contact.drag && list) {
            svg.classList.add("scrolling");
            list.move(list.position + sy - y);
        }
    };
    svg.onlostpointercapture = svg.onpointercancel = (event) => {
        if (contact?.id === event.pointerId) resetDrag();
    };
    svg.onpointerup = (event) => {
        if (contact?.id !== event.pointerId) return;
        const { start, at, drag } = contact;
        contact = undefined;
        const end = point(event),
            dy = start[1] - end[1];
        if (version !== at) {
            resetDrag();
            caption.textContent = "Dial changed. Try again.";
            return;
        }
        // A drag that doubles back must never become a tap on a setting.
        if (drag && Math.abs(dy) <= 10) {
            resetDrag();
            return;
        }
        if (frames) {
            if (list?.limit) show(((list.position + dy) * (frames.length - 1)) / list.limit);
            return;
        }
        if (list && Math.abs(dy) > 10) list.move(list.position + dy);
        busy = "touch";
        caption.textContent = "Sending...";
        sendInput(at, "touch " + [...start, ...end].join(" "));
    };
    function show(n) {
        index = Math.max(0, Math.min(n, frames.length - 1));
        resetDrag();
        // Each saved window starts on a row boundary. Retain the distance in between.
        position.hidden = frames.length < 2;
        paint(frames[Math.floor(index)], !position.hidden);
        svg.classList.toggle("interactive", Boolean(list?.limit));
        if (list?.limit && !position.hidden) {
            const fraction = index / (frames.length - 1);
            list.position = Math.round(fraction * list.limit);
            list.move(list.position);
            position.textContent = "Swipe or turn the rim | " + Math.round(fraction * 100) + "%";
        }
    }
    return {
        inputResult(status, tag) {
            if (!busy) return;
            if (busy === "wheel" && status === 204 && tag) {
                nextTag = tag;
                if (version === tag || version !== sentVersion) resume();
                return;
            }
            if (status !== 204 || tag === version) resetDrag();
            busy = undefined;
            cancelSteps();
            caption.textContent =
                status === 204
                    ? guide
                    : status === 409
                      ? "Dial changed. Try again."
                      : status === 403
                        ? "Use the puck for this action."
                        : "Input unavailable. Check the puck.";
        },
        live(commands, inputVersion) {
            tabs.hidden = position.hidden = true;
            const changed = version !== inputVersion;
            version = inputVersion;
            svg.classList.toggle("interactive", Boolean(version));
            if (changed && busy !== "wheel") cancelSteps();
            if (busy !== "touch") caption.textContent = version ? guide : "Live | View only";
            frames = undefined;
            if (changed) resetDrag();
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
            for (const name of ["Home", "Scenes", "Keypad", "Settings"]) {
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
            resetDrag();
            version = list = undefined;
            busy = undefined;
            cancelSteps();
            knob.enable(false);
            svg.classList.remove("interactive");
            root.hidden = true;
            tabs.replaceChildren();
            svg.replaceChildren();
            frames = undefined;
        },
    };
}
