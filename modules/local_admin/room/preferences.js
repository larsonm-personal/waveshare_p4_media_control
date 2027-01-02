/* global api, bindFirmware, dialPreview, el, pollState, RejectedRequest, report, saveFile, settingsEditor, show, withSetup, write */
/* exported bindEditor, reviewOnPuck */
"use strict";

// A lost response can only trigger a status read. Never resubmit a draft.
// The request number is a correlation tag, not a session credential.
async function reviewOnPuck(route, form, onWithdraw) {
    const dialog = el("localReview");
    const cancel = el("withdrawReview");
    const request = Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) =>
        b.toString(16).padStart(2, "0"),
    ).join("");
    let withdraw = false;
    dialog.oncancel = (event) => {
        event.preventDefault();
        cancel.click();
    };
    cancel.disabled = false;
    cancel.onclick = () => {
        withdraw = true;
        // A grant can arrive in the same response that was in flight
        // when the phone withdrew. Stop any following transfer now.
        onWithdraw?.();
        cancel.disabled = true;
        report("reviewNotice", "Withdrawing request...");
    };
    write("reviewChanges", "");
    write("reviewCode", "");
    report("reviewNotice", "Sending for local review...");
    dialog.showModal();
    let operation = { ...form, request };
    const stop = Date.now() + 130000;
    try {
        while (Date.now() < stop) {
            try {
                const result = await api(route, operation);
                if (result.request !== request) throw Error("Review number changed.");
                if (result.state !== "waiting") return result;
                write("reviewCode", result.code);
                write("reviewChanges", result.detail || result.changes);
                if (!withdraw)
                    report(
                        "reviewNotice",
                        "If the codes match, approve on the puck within " + result.seconds + " seconds.",
                    );
            } catch (error) {
                if (error instanceof RejectedRequest) throw error;
                report("reviewNotice", "Reply interrupted. Checking the result...", true);
            }
            await new Promise((resolve) => {
                setTimeout(resolve, 900);
            });
            operation = { request, action: withdraw ? "cancel" : "status" };
        }
        throw Error("No receipt. Check the settings before trying again.");
    } finally {
        dialog.close();
        cancel.onclick = null;
        dialog.oncancel = null;
        write("reviewCode", "");
    }
}

async function saveDraft(form) {
    const result = await reviewOnPuck("configuration", { ...form, action: "review" });
    if (result.state === "cancelled")
        throw Error("Review cancelled or expired. Saved settings are unchanged.");
    if (result.state !== "saved") throw Error("Could not confirm the save. Reopen settings to check.");
    await pollState();
    return "Saved " + result.changes + ".";
}

// A modal keeps live taps and keyboard shortcuts out of the draft. The
// second preview never receives an input callback.
function bindEditor() {
    const dialog = el("buttonDialog"),
        menu = el("preferences"),
        root = el("settingsEditor");
    const preview = dialPreview(el("draftPreview"));
    const editor = settingsEditor(root, submit, () => dialog.close(), preview, true);
    const expired = "Setup or saved settings changed. Copy any edits, then reopen the editor.";
    let revision, opening, setupRevision, sectionOpen;
    const abandon = () => {
        opening = undefined;
    };
    menu.addEventListener("close", abandon);
    el("roomGuide").addEventListener("close", abandon);
    dialog.oncancel = (event) => {
        if (root.inert) event.preventDefault();
    };
    dialog.onclose = () => {
        sectionOpen = undefined;
        preview.close();
        editor.close();
    };
    const output = () =>
        menu.open ? "preferencesResult" : el("roomGuide").open ? "guideNotice" : "feedback";
    async function open(button, name) {
        button.disabled = true;
        // An open request belongs to the last section selected in this
        // visit. A slower request must never replace someone's new draft.
        const pages = name === "pages";
        const request = { pages };
        opening = request;
        const messages = output();
        const active = () => opening === request && messages === output();
        report(messages, "");
        try {
            const data = pages
                ? await api("buttons")
                : await api("configuration", { action: "open", section: name });
            if (!active()) return;
            if (!pages && data.revision !== setupRevision) {
                report(messages, "Setup or saved settings changed. Choose the editor again.", true);
                return;
            }
            revision = data.revision;
            sectionOpen = name;
            editor.open(name, pages ? data : data.data);
            dialog.showModal();
            dialog.scrollTop = 0;
        } catch (error) {
            if (active()) report(messages, error.message, true);
        } finally {
            if (opening === request) abandon();
            button.disabled = false;
        }
    }
    for (const name of ["Buttons", "Pages", "Display", "Scenes", "Room"]) {
        const button = el("edit" + name);
        const pages = name === "Buttons" || name === "Pages";
        button.onclick = () =>
            pages ? open(button, "pages") : withSetup(() => open(button, name.toLowerCase()));
    }
    function checkRevision(section) {
        if (section !== "pages" && revision !== setupRevision) throw Error(expired);
    }
    async function submit(section, bytes, render) {
        const draft = new TextDecoder().decode(bytes);
        try {
            const pages = section === "pages";
            checkRevision(section);
            if (render) {
                const result = await api(pages ? "buttons" : "configuration", {
                    revision,
                    action: "preview",
                    section,
                    draft,
                });
                checkRevision(section);
                editor.showDraft(result);
                if (section !== "room") el("draftPreview").scrollIntoView({ block: "nearest" });
                return;
            }
            let message;
            if (pages) {
                await api("buttons", { revision, action: "apply", draft });
                await pollState();
                message = "Updated files in the pages folder.";
            } else {
                message = await saveDraft({ section, revision, draft });
            }
            dialog.close();
            report(output(), message);
        } catch (error) {
            editor.result(0, error.message);
        }
    }
    el("puckSettings").onclick = () => {
        report("preferencesResult", "");
        menu.showModal();
        menu.scrollTop = 0;
    };
    el("closeSettings").onclick = () => menu.close();
    const resetBackups = bindBackups(menu);
    bindFirmware();
    return (next) => {
        const previous = setupRevision;
        setupRevision = next;
        // A first unlock can be completing the file picker's own prompt.
        // Later changes end the previous window, even between dashboard polls.
        if (previous === undefined || previous === next) return;
        if (opening && !opening.pages) abandon();
        resetBackups();
        if (dialog.open && sectionOpen !== "pages" && !root.inert) editor.result(0, expired);
    };
}

function bindBackups(menu) {
    const input = el("backupFile"),
        download = el("downloadSettings"),
        restore = el("restoreSettings");
    let checked,
        visit = {};
    const active = (token) => menu.open && token === visit;
    function clear() {
        checked = undefined;
        show("restoreSettings", false);
        report("fileReport", "");
    }
    function reset() {
        // A closed menu or retired setup window cannot arm Restore later.
        visit = {};
        input.disabled = false;
        download.disabled = false;
        input.value = "";
        clear();
    }
    menu.onclose = reset;
    download.onclick = () =>
        withSetup(async () => {
            const token = visit;
            download.disabled = true;
            try {
                const { data } = await api("configuration", { action: "open", section: "backup" });
                if (active(token)) saveFile("puck-settings.json", JSON.stringify(data), "application/json");
            } catch (error) {
                if (active(token)) report("preferencesResult", error.message, true);
            } finally {
                if (active(token)) download.disabled = false;
            }
        });
    input.onchange = () => {
        clear();
        const file = input.files[0];
        input.value = "";
        if (!file) return;
        if (!file.size || file.size > 16640) {
            report("fileReport", "Select a JSON backup up to 16,640 bytes.", true);
            return;
        }
        const token = visit;
        withSetup(async () => {
            if (!active(token)) return;
            input.disabled = true;
            report("fileReport", "Checking " + file.name + " on the puck...");
            try {
                const draft = new TextDecoder("utf-8", { fatal: true }).decode(await file.arrayBuffer());
                if (!active(token)) return;
                const { revision } = await api("configuration", { section: "restore", action: "open" });
                if (!active(token)) return;
                const form = { section: "restore", revision, draft };
                const result = await api("configuration", { ...form, action: "preview" });
                if (!active(token)) return;
                if (!result.changes) {
                    report("fileReport", "These settings are already in use.");
                    return;
                }
                checked = form;
                report(
                    "fileReport",
                    file.name +
                        " will replace " +
                        result.changes +
                        ". Volume will be disabled until you set a limit for this receiver.",
                );
                show("restoreSettings", true);
            } catch (error) {
                if (active(token)) report("fileReport", error.message, true);
            } finally {
                if (active(token)) input.disabled = false;
            }
        });
    };
    restore.onclick = async () => {
        const form = checked;
        if (!form) return;
        clear();
        try {
            report(
                "fileReport",
                (await saveDraft(form)) + " Check the receiver limit before adjusting volume.",
            );
        } catch (error) {
            report("fileReport", error.message, true);
        }
    };
    return reset;
}
