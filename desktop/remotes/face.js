/* exported RemoteFace */
// Handset coordinates stay in the image's original units. The caller owns
// selection, scrolling and what (if anything) a tap should do.
const RemoteFace = (() => {
    function svg(tag, attributes) {
        const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
        for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
        return node;
    }

    function draw(face, p) {
        const { width, height } = p.image;
        face.setAttribute("viewBox", "0 0 " + width + " " + height);
        face.setAttribute("aria-label", p.name);
        face.replaceChildren(svg("image", { href: p.picture, width, height }));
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
    return { draw, add, select };
})();
