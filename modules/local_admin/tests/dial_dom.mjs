// Small SVG stand-in shared by the gesture and firmware transport tests.
export function element(_namespace, localName) {
    return {
        localName,
        children: [],
        attrs: {},
        classList: { add() {}, toggle() {}, remove() {} },
        closest() {
            return null;
        },
        append(child) {
            child.parentNode = this;
            this.children.push(child);
        },
        remove() {
            const siblings = this.parentNode.children;
            siblings.splice(siblings.indexOf(this), 1);
        },
        getAttribute(name) {
            return this.attrs[name];
        },
        replaceChildren() {
            this.children = [];
        },
        querySelector() {
            return this.children.find((c) => c.attrs["aria-pressed"] === "true");
        },
        click() {
            this.onclick();
        },
        setAttribute(name, value) {
            this.attrs[name] = value;
        },
    };
}
