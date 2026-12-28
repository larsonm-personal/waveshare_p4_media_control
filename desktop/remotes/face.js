/* exported RemoteFace */
// Handset coordinates stay in the image's original units. The caller owns
// selection, scrolling and what (if anything) a tap should do.
const RemoteFace = (() => {
    function svg(tag, attributes) {
        const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
        for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
        return node;
    }

    function buttonArea({ image, buttons }) {
        const { width, height } = image;
        const gap = width / 40; // Leave room for the selection outline.
        let left = width,
            right = 0,
            top = height,
            bottom = 0;
        for (const key of buttons) {
            for (const [x, y] of key.polygon) {
                left = Math.min(left, x);
                right = Math.max(right, x);
                top = Math.min(top, y);
                bottom = Math.max(bottom, y);
            }
        }
        return {
            width,
            height,
            left: Math.max(0, left - gap),
            right: Math.min(width, right + gap),
            top: Math.max(0, top - gap),
            bottom: Math.min(height, bottom + gap),
        };
    }

    function artwork(face, p) {
        const { width, height } = p.image;
        face.replaceChildren(svg("image", { href: p.picture, width, height }));
    }

    function draw(face, p, trim = false) {
        const { width, height } = p.image;
        const area = trim ? buttonArea(p) : { width, height, left: 0, top: 0, right: width, bottom: height };
        face.setAttribute("viewBox", [0, area.top, width, area.bottom - area.top].join(" "));
        face.setAttribute("aria-label", p.name);
        artwork(face, p);
        return area;
    }

    function add(face, key, kind) {
        const region = svg("polygon", {
            points: key.polygon.map((p) => p.join(",")).join(" "),
            class: kind,
        });
        const title = svg("title", {});
        title.textContent = key.label;
        region.append(title);
        face.append(region);
        return region;
    }

    function select(face, region) {
        face.querySelector(".selected")?.classList.remove("selected");
        region.classList.add("selected");
    }
    // Use only original key tags. Overrides and IR assignments never change visibility.
    function hiddenKeys(profile, hideTags) {
        return profile.buttons.filter((b) => b.tags?.some((t) => hideTags.includes(t)));
    }

    // A row spans the union of overlapping key heights. A partially
    // occupied row keeps its spacing, even if its widest key is hidden.
    function compact(profile, xml, hidden) {
        const buttons = profile.buttons.filter((b) => !hidden.includes(b));
        const spans = profile.buttons.map((key) => {
            const ys = key.polygon.map((point) => point[1]);
            return { top: Math.min(...ys), bottom: Math.max(...ys), visible: !hidden.includes(key) };
        });
        const rows = [];
        for (const span of spans.sort((a, b) => a.top - b.top)) {
            const last = rows.at(-1);
            if (!last || span.top >= last.bottom) rows.push(span);
            else {
                last.bottom = Math.max(last.bottom, span.bottom);
                last.visible ||= span.visible;
            }
        }
        const cuts = [];
        for (let i = 0; i < rows.length && buttons.length;) {
            if (rows[i].visible) {
                ++i;
                continue;
            }
            const first = i;
            while (i < rows.length && !rows[i].visible) ++i;
            const top = rows[first].top,
                bottom = rows[i - 1].bottom;
            const margins = [];
            if (first) margins.push(top - rows[first - 1].bottom);
            if (i < rows.length) margins.push(rows[i].top - bottom);
            cuts.push({ bottom, size: bottom - top + Math.min(...margins) });
        }
        if (!cuts.length) return { buttons, image: profile.image };
        const offsets = new Map();
        const moved = buttons.map((key) => {
            let shift = 0;
            for (const gap of cuts) if (key.polygon[0][1] >= gap.bottom) shift += gap.size;
            offsets.set("key-" + key.id, shift);
            return { ...key, polygon: key.polygon.map(([x, y]) => [x, y - shift]) };
        });
        const removed = cuts.reduce((sum, cut) => sum + cut.size, 0);
        const height = profile.image.height - removed;
        function transform(node, prefix) {
            node.setAttribute("transform", (prefix + " " + (node.getAttribute("transform") ?? "")).trim());
        }
        function reposition(parent, shift = 0) {
            for (const node of parent.children) {
                const tag = node.localName;
                if (["defs", "style", "title", "desc"].includes(tag)) continue;
                if (node.id === "case") {
                    transform(node, "scale(1 " + (height / profile.image.height).toFixed(6) + ")");
                    continue;
                }
                shift = node.id === "footer" ? removed : (offsets.get(node.id) ?? shift);
                if (tag === "g") reposition(node, shift);
                else if (shift && tag === "text" && node.hasAttribute("y"))
                    node.setAttribute("y", Number(node.getAttribute("y")) - shift);
                else if (shift) transform(node, "translate(0 -" + shift + ")");
            }
        }
        reposition(xml.documentElement);
        xml.documentElement.setAttribute("height", height);
        xml.documentElement.setAttribute("viewBox", "0 0 " + profile.image.width + " " + height);
        return { buttons: moved, image: { ...profile.image, height } };
    }

    function filtered(profile, hideTags) {
        const hidden = hiddenKeys(profile, hideTags);
        if (!hidden.length) return profile;
        const bytes = Uint8Array.from(atob(profile.picture.split(",")[1]), (c) => c.charCodeAt(0));
        const xml = new DOMParser().parseFromString(new TextDecoder().decode(bytes), "image/svg+xml");
        for (const key of hidden) {
            const node = xml.getElementById("key-" + key.id);
            const caption = node.nextElementSibling;
            if (node.localName === "polygon" && caption?.localName === "text") caption.remove();
            node.remove();
        }
        // Leave the validated artwork in an image, never insert it as live markup.
        return {
            ...profile,
            ...compact(profile, xml, hidden),
            picture: "data:image/svg+xml," + encodeURIComponent(new XMLSerializer().serializeToString(xml)),
        };
    }

    function visibility(panel, profile, initial, changed) {
        const tags = new Set(profile.buttons.flatMap((b) => b.tags ?? []));
        panel.hidden = !tags.size;
        const summary = document.createElement("summary");
        const message = document.createElement("small");
        message.setAttribute("role", "status");
        panel.replaceChildren(summary);
        const hidden = new Set(initial);
        function update() {
            const count = hiddenKeys(profile, [...hidden]).length;
            summary.textContent = count ? "Hide buttons (" + count + " hidden)" : "Hide buttons";
            message.textContent = count === profile.buttons.length ? "Keep at least one button visible." : "";
            return count < profile.buttons.length;
        }
        for (const tag of [...tags].sort()) {
            const label = document.createElement("label");
            const box = document.createElement("input");
            box.type = "checkbox";
            box.value = tag;
            box.checked = hidden.has(tag);
            const name = tag[0].toUpperCase() + tag.slice(1).replaceAll("_", " ").replace(" tv", " TV");
            const count = profile.buttons.filter((b) => b.tags?.includes(tag)).length;
            label.append(box, name + " (" + count + ")");
            panel.append(label);
            box.onchange = () => {
                if (box.checked) hidden.add(tag);
                else hidden.delete(tag);
                if (!update()) {
                    box.checked = false;
                    hidden.delete(tag);
                    update();
                    message.textContent = "Keep at least one button visible.";
                    return;
                }
                changed([...hidden]);
            };
        }
        panel.append(message);
        if (!update()) panel.open = true;
    }

    function sources(profile, key) {
        const lines = [];
        if (key?.tags?.length) lines.push("Tags - " + key.tags.join(", "));
        if (key?.ip) lines.push("IP - " + profile.ip.protocol + " / " + key.ip.command);
        if (key?.ir) {
            const { database, profile: path, button } = { ...profile.ir, ...key.ir };
            const kind = key.ir_allowed ? "IR candidate" : "IR reference only";
            lines.push(kind + " - " + database + " / " + path + " / " + button);
            if (key.ir.uncertainty) lines.push("Tentative match - " + key.ir.uncertainty);
        }
        return lines;
    }
    return { artwork, draw, add, select, sources, filtered, visibility };
})();
