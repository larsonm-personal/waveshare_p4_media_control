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
    return { artwork, draw, add, select };
})();
