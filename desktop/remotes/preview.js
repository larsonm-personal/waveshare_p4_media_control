/* global RemoteFace */
(() => {
    const get = (id) => document.getElementById(id);
    const profiles = JSON.parse(get("profiles").textContent);
    const face = get("face");
    const viewport = face.parentElement;
    const keys = get("keys");
    const picker = get("picker");
    const zoom = get("zoom");
    const scales = [1, 1.5, 2];
    let level = 0;

    function button(text) {
        const node = document.createElement("button");
        node.type = "button";
        node.textContent = text;
        node.setAttribute("aria-pressed", "false");
        return node;
    }

    function center(container, item) {
        const outer = container.getBoundingClientRect();
        const inner = item.getBoundingClientRect();
        container.scrollBy(
            (inner.left + inner.right - outer.left - outer.right) / 2,
            (inner.top + inner.bottom - outer.top - outer.bottom) / 2,
        );
    }

    function scale(next) {
        const ratio = scales[next] / scales[level];
        const view = viewport.getBoundingClientRect();
        const bounds = face.getBoundingClientRect();
        const centerX = (view.left + viewport.clientWidth / 2 - bounds.left) * ratio;
        const centerY = (view.top + viewport.clientHeight / 2 - bounds.top) * ratio;
        level = next;
        zoom.textContent = level ? scales[level] + "x" : "Fit width";
        zoom.title = "Change zoom to " + scales[(level + 1) % scales.length] + "x";
        face.style.width = 100 * scales[level] + "%";
        face.style.maxWidth = 350 * scales[level] + "px";
        const scaled = face.getBoundingClientRect();
        viewport.scrollBy(
            scaled.left + centerX - view.left - viewport.clientWidth / 2,
            scaled.top + centerY - view.top - viewport.clientHeight / 2,
        );
    }

    function addKey(profile, key) {
        const value = key.action?.key ?? key.action?.value ?? (key.action ? "Learned IR key" : "Unassigned");
        const kind = key.action ? "mapped" : "gap";
        const region = RemoteFace.add(face, key, kind);
        const row = button(key.label);
        row.className = "key " + kind;
        const code = document.createElement("span");
        if (["receiver.input", "receiver.volume"].includes(key.action?.action))
            code.textContent = "Receiver / " + value;
        else if (key.action?.action === "tv.input") code.textContent = "TV / " + value;
        else if (key.action?.action === "receiver.compression") code.textContent = "DRC / " + value;
        else code.textContent = value;
        if (key.ip) code.textContent = key.ip.command;
        row.append(code);
        keys.append(row);

        function select() {
            RemoteFace.select(face, region);
            keys.querySelector('[aria-pressed="true"]')?.setAttribute("aria-pressed", "false");
            row.setAttribute("aria-pressed", "true");
            get("caption").textContent = key.label;
            get("caption").parentElement.scrollTop = 0;
            get("intent").className = kind;
            get("intent").textContent = key.unavailable ?? key.action.action + " / " + value;
            get("sources").textContent = RemoteFace.sources(profile, key).join("\n");
            get("revision").hidden = !key.ir;
            get("revision").open = false;
            get("pin").textContent = key.ir ? profile.ir.revision : "";
        }

        region.onclick = () => {
            select();
            center(keys, row);
        };
        row.onclick = () => {
            select();
            if (picker.clientWidth) document.querySelector("main").scrollIntoView({ block: "start" });
            center(viewport, region);
        };
    }

    const filters = profiles.map(() => []);
    function openProfile(index) {
        const p = profiles[index];
        picker.selectedIndex = index;
        Array.from(get("handsets").children).forEach((entry, i) =>
            entry.setAttribute("aria-pressed", String(i === index)),
        );
        RemoteFace.visibility(get("visibility"), p, filters[index], (tags) => {
            filters[index] = tags;
            refresh(p, tags);
        });
        refresh(p, filters[index]);
    }

    function refresh(original, tags) {
        const p = RemoteFace.filtered(original, tags);
        RemoteFace.draw(face, p);
        keys.replaceChildren();
        p.buttons.forEach((key) => addKey(p, key));
        get("sources").textContent = "";
        get("revision").hidden = true;
        const count = p.buttons.length;
        const mapped = p.buttons.filter((k) => k.action).length;
        get("regions").textContent = count + " buttons";
        get("mapped").textContent = mapped + " mapped";
        get("gaps").textContent = count - mapped + " unassigned";
        get("irCount").textContent = p.buttons.filter((k) => k.ir).length + " IR refs";
        get("caption").textContent = p.name;
        get("intent").className = "";
        get("intent").textContent = "Tap a key or choose one from the button map.";
        scale(0);
        viewport.scrollTo(0, 0);
        keys.scrollTop = 0;
    }

    profiles.forEach((p, index) => {
        picker.add(new Option(p.name));
        const item = button("");
        item.className = "handset";
        const img = new Image();
        img.src = p.picture;
        img.alt = "";
        const label = document.createElement("span");
        const name = document.createElement("strong");
        const model = document.createElement("small");
        const [title, ...detail] = p.name.split(" / ");
        name.textContent = title;
        model.textContent = detail.join(" / ") || p.id;
        label.append(name, model);
        item.append(img, label);
        item.onclick = () => openProfile(index);
        get("handsets").append(item);
    });
    get("total").textContent = profiles.length + " layouts";
    picker.onchange = () => openProfile(picker.selectedIndex);
    zoom.onclick = () => scale((level + 1) % scales.length);
    get("outlines").onchange = () => face.classList.toggle("show", get("outlines").checked);
    openProfile(0);
})();
