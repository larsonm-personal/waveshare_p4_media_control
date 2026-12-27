/* global displayFields, haFields, pageFields, roomFields, sceneFields */
/* exported settingsEditor */

// Shared form / JSON session for both browser clients. Only the P4 can accept a draft.
function settingsEditor(root, submit, cancel, preview, direct = false) {
    root.innerHTML = `
        <div class="settingsHead">
            <strong></strong>
            <select id="buttonDefaults" aria-label="Restore defaults" hidden>
                <option value="" selected disabled>Restore defaults</option>
                <option value="all">All pages and shortcuts</option>
                <optgroup label="One page"></optgroup>
            </select>
            <button type="button" id="settingsMode">Edit JSON</button>
        </div>
        <form id="settingsForm">
            <fieldset></fieldset>
            <textarea id="settingsJson" rows="14" spellcheck="false" autocomplete="off" autocapitalize="off" hidden></textarea>
            <p role="status" id="settingsHint"></p>
            <div class="settingsActions">
                <button type="submit" id="previewDraft">Preview draft</button>
                <button class="primary">Review on puck</button>
                <button id="cancelEdit" type="button">Cancel</button>
            </div>
        </form>`;
    const form = root.querySelector("form"),
        fields = form.querySelector("fieldset");
    const json = form.querySelector("textarea"),
        toggle = root.querySelector("#settingsMode");
    const hint = form.querySelector("#settingsHint");
    const restore = root.querySelector("#buttonDefaults");
    const onePage = restore.querySelector("optgroup");
    if (direct) form.querySelector(".primary").textContent = "Apply buttons";
    let section, controls, draft, dirty;

    function say(text, warning = false) {
        if (hint.textContent !== text) hint.textContent = text;
        hint.classList.toggle("warning", warning);
    }
    function mode(raw) {
        fields.disabled = fields.hidden = raw;
        json.hidden = !raw;
        // A partial reset needs a complete form. Never reserialize a literal JSON edit here.
        onePage.disabled = raw;
        onePage.label = raw ? "Show form to restore one page" : "One page";
        toggle.textContent = raw ? "Show form" : "Edit JSON";
        say(raw ? controls.jsonGuide : controls.guide);
    }
    function fill(value) {
        controls.fill(value);
        draft = value;
        dirty = false;
        mode(false);
    }
    const draftLimit = () => (section === "pages" ? 16 : 8);
    function format(value) {
        const text = JSON.stringify(value, null, section === "pages" ? 1 : 2);
        // Compact large form drafts only. Literal edits still go through duplicate-key validation.
        return section === "pages" && new TextEncoder().encode(text).length > draftLimit() * 1024
            ? JSON.stringify(value)
            : text;
    }
    function sync() {
        if (fields.hidden || !dirty) return;
        controls.write(draft);
        json.value = format(draft);
        dirty = false;
    }
    fields.oninput = fields.onchange = () => {
        if (section === "ha") return;
        preview.stale();
        dirty = true;
        say(controls.guide);
    };
    json.oninput = () => {
        preview.stale();
        say(controls.jsonGuide);
    };
    toggle.onclick = () => {
        if (json.hidden) {
            if (!form.reportValidity()) return;
            sync();
            mode(true);
        } else {
            try {
                fill(JSON.parse(json.value));
            } catch {
                say("The form needs complete settings. Check the JSON or submit it for validation.", true);
            }
        }
    };
    root.querySelector("#cancelEdit").onclick = cancel;
    form.onsubmit = (event) => {
        event.preventDefault();
        if (!controls || root.inert) return;
        const render = event.submitter?.id === "previewDraft";
        if (section === "ha") {
            const value = controls.request(render);
            if (!value) return;
            root.inert = true;
            say(render ? "Checking the connection..." : "Preparing review on the puck...");
            submit(section, new TextEncoder().encode(JSON.stringify(value)), render);
            return;
        }
        sync();
        // Literal JSON edits, including duplicate keys, reach the firmware validator.
        const bytes = new TextEncoder().encode(json.value);
        if (!bytes.length || bytes.length > draftLimit() * 1024) {
            say("Use a draft up to " + draftLimit() + " KiB.", true);
            return;
        }
        root.inert = true;
        say(
            render && section !== "room"
                ? "Drawing draft on the puck..."
                : "Checking settings on the puck...",
        );
        submit(section, bytes, render);
    };
    return {
        open(name, data, readSection) {
            section = name;
            toggle.hidden = name === "ha";
            restore.hidden = name !== "pages";
            const review = form.querySelector(".primary");
            review.disabled = review.formNoValidate = false;
            if (name === "ha") {
                root.querySelector("strong").textContent = "Home Assistant";
                fields.disabled = fields.hidden = false;
                json.hidden = true;
                json.value = "";
                controls = haFields(fields, data, say, readSection);
                say(
                    data.invalid
                        ? "Check saved credentials or forget this connection."
                        : data.enrolled
                          ? "Find devices to change assignments. Saved links stay active until you approve an edit."
                          : "Find Home Assistant or enter an HTTPS address. Then check the token and devices.",
                    data.invalid,
                );
                root.hidden = root.inert = false;
                return;
            }
            const value = name === "display" ? data : data[name];
            form.querySelector("#previewDraft").textContent =
                name === "room" ? "Check draft" : "Preview draft";
            // The live host only ships the page editor.
            if (name === "pages") {
                controls = pageFields(fields, data);
                onePage.replaceChildren();
                for (const label of controls.resets.keys()) onePage.append(new Option(label, label));
                restore.onchange = () => {
                    const scope = restore.value;
                    restore.value = "";
                    const all = scope === "all";
                    const question = all
                        ? "Replace all pages and shortcuts in this draft with their defaults? Pairings stay in place."
                        : "Restore " + scope + " in this draft? Other pages stay as edited.";
                    if (!confirm(question)) return;
                    if (!all) sync();
                    preview.stale();
                    json.value = format(all ? data.defaults : controls.resets.get(scope)(draft));
                    fill(JSON.parse(json.value));
                    say("Defaults loaded into the draft. Cancel to keep the saved layout.");
                };
            } else if (name === "display") controls = displayFields(fields, data);
            else if (name === "scenes") controls = sceneFields(fields, data);
            else controls = roomFields(fields, data);
            root.querySelector("strong").textContent = controls.title;
            json.setAttribute("aria-label", controls.title + " JSON");
            json.value = format(value);
            fill(value);
            root.hidden = root.inert = false;
        },
        showDraft(pages) {
            if (!controls) return;
            root.inert = false;
            if (section === "ha") {
                controls.show(pages);
                return;
            }
            if (section === "room") {
                say("Room settings are valid. Choose Review on puck to request approval.");
                return;
            }
            const tab = fields.querySelector('.pageTabs [aria-pressed="true"]');
            const selected = tab?.textContent === "Home" ? controls.previewPage() : tab?.textContent;
            preview.open(pages, true, section === "scenes" ? "Scenes" : fields.hidden ? null : selected);
            say(
                direct
                    ? "Preview only. Apply buttons to save."
                    : "Preview only. Choose Review on puck to request approval.",
            );
        },
        result(status, message) {
            root.inert = false;
            if (message) say(message, true);
            if (status === 200) say("These settings are already in use.");
            if (status === 422) say(controls.problem(), true);
        },
        close() {
            root.hidden = true;
            json.value = "";
            restore.onchange = null;
            onePage.replaceChildren();
            fields.replaceChildren();
            controls = draft = undefined;
        },
    };
}
