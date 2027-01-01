// Minimal, per-test stand-ins for the room scripts. No layout or timers.
export function node() {
    return {
        children: [],
        classList: { toggle() {} },
        showModal() {
            this.open = true;
        },
        close() {
            this.open = false;
        },
        setAttribute() {},
        before() {},
        focus() {},
        querySelector() {
            return null;
        },
        append(...items) {
            this.children.push(...items);
        },
        replaceChildren(...items) {
            this.children = items;
        },
        replaceWith() {},
        get text() {
            return [this.textContent, ...this.children.map((c) => c.text ?? c)].join(" ");
        },
    };
}
export function roomElements() {
    const elements = new Map();
    function el(id) {
        if (!elements.has(id)) elements.set(id, node());
        return elements.get(id);
    }
    const write = (id, value) => {
        el(id).textContent = value;
    };

    function show(id, visible) {
        el(id).hidden = !visible;
    }
    return { el, show, write };
}
