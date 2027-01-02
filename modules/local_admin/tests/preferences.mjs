// Resolve reads in a different order from the taps. Use this against
// both source and the compressed JavaScript served by the P4.
import assert from "node:assert/strict";
import { runInNewContext } from "node:vm";

export async function preferencesTest(source) {
    const controls = new Map();
    function el(name) {
        if (!controls.has(name)) {
            const element = Object.assign(new EventTarget(), {
                open: false,
                disabled: false,
                hidden: true,
                showModal() {
                    this.open = true;
                },
                close() {
                    this.open = false;
                    this.dispatchEvent(new Event("close"));
                    this.onclose?.();
                },
            });
            controls.set(name, element);
        }
        return controls.get(name);
    }
    const opens = [],
        downloads = [],
        calls = [];
    let submit;
    const previews = [];
    const bind = runInNewContext(source + "\n;bindEditor", {
        el,
        TextDecoder,
        withSetup: (task) => task(),
        bindFirmware() {},
        dialPreview: () => ({ close() {} }),
        settingsEditor: (_, send) => {
            submit = send;
            return {
                open: (name) => opens.push(name),
                showDraft: (draft) => previews.push(draft),
                result: (_, message) => {
                    el("settingsHint").text = message;
                },
                close() {},
            };
        },
        report: (name, value) => {
            el(name).text = value;
        },
        show: (name, value) => {
            el(name).hidden = !value;
        },
        saveFile: (name) => downloads.push(name),
        api(route, form) {
            const wait = Promise.withResolvers();
            calls.push({ route, form, ...wait });
            return wait.promise;
        },
    });
    const sync = bind();
    sync("second");
    const reopen = () => {
        el("closeSettings").onclick();
        el("puckSettings").onclick();
    };
    el("puckSettings").onclick();
    const late = el("editDisplay").onclick();
    const first = el("editScenes").onclick();
    calls[1].resolve({ revision: "second", data: {} });
    await first;
    calls[0].resolve({ revision: "first", data: {} });
    await late;
    assert.deepEqual(opens, ["scenes"], "a slower response replaced the open scene draft");
    el("buttonDialog").close();
    const old = el("editRoom").onclick();
    reopen();
    calls[2].resolve({ revision: "old", data: {} });
    await old;
    assert.deepEqual(opens, ["scenes"], "reopening settings revived an old editor");
    const download = el("downloadSettings").onclick();
    reopen();
    calls[3].resolve({ data: { old: true } });
    await download;
    assert.deepEqual(downloads, [], "download escaped a closed menu");

    const input = el("backupFile");
    const file = new Blob(['{"volume":false}']);
    const choose = () => {
        input.files = [Object.assign(file, { name: "preview.json" })];
        input.onchange();
    };
    const tick = () =>
        new Promise((resolve) => {
            setImmediate(resolve);
        });
    choose();
    await tick();
    assert.equal(calls[4].form.action, "open");
    calls[4].resolve({ revision: "old" });
    await tick();
    assert.equal(calls[5].form.action, "preview");
    reopen();
    assert.equal(input.disabled, false);
    choose();
    await tick();
    calls[5].resolve({ changes: "the previous room" });
    await tick();
    assert.equal(el("restoreSettings").hidden, true);
    assert.equal(input.disabled, true, "an old reply re-enabled a busy picker");
    calls[6].resolve({ revision: "second" });
    await tick();
    calls[7].resolve({ changes: "the new display" });
    await tick();
    assert.equal(el("restoreSettings").hidden, false);
    assert.match(el("fileReport").text, /the new display/);
    assert.equal(input.disabled, false);
    sync("second");
    assert.equal(el("restoreSettings").hidden, false, "an ordinary poll lost the restore preview");
    sync(undefined);
    assert.equal(el("restoreSettings").hidden, true, "locking setup left Restore active");
    await el("restoreSettings").onclick();
    assert.equal(calls.length, 8);

    sync("third");
    const oldDownload = el("downloadSettings").onclick();
    const oldOpen = el("editDisplay").onclick();
    // A different tab can reopen setup between two full dashboard reads.
    sync("fourth");
    calls[8].resolve({ data: { old: true }, revision: "third" });
    calls[9].resolve({ data: {}, revision: "third" });
    await Promise.all([oldDownload, oldOpen]);
    assert.deepEqual(downloads, []);
    assert.deepEqual(opens, ["scenes"]);
    assert.equal(el("downloadSettings").disabled, false);

    const room = el("editRoom").onclick();
    calls[10].resolve({ data: {}, revision: "fourth" });
    await room;
    const bytes = new TextEncoder().encode("{}");
    const preview = submit("room", bytes, true);
    sync(undefined);
    calls[11].resolve({ changes: "old room" });
    await preview;
    assert.deepEqual(previews, []);
    assert.equal(el("buttonDialog").open, true, "locking setup erased the open draft");
    assert.match(el("settingsHint").text, /reopen/i);
    sync("fifth");
    el("settingsHint").text = "";
    await submit("room", bytes, false);
    assert.match(el("settingsHint").text, /reopen/i);
    assert.equal(calls.length, 12, "old draft submitted in a replacement window");
    el("buttonDialog").close();

    const pages = el("editButtons").onclick();
    sync(undefined);
    calls[12].resolve({ revision: "pages", pages: {} });
    await pages;
    assert.deepEqual(opens, ["scenes", "room", "pages"], "button editing should work while locked");
    el("buttonDialog").close();

    // Retire a restore in flight while keeping the same menu open.
    async function previewBackup(revision) {
        sync(revision);
        choose();
        await tick();
        const open = calls.at(-1);
        assert.equal(open.form.action, "open");
        open.resolve({ revision });
        await tick();
        const pending = calls.at(-1);
        assert.equal(pending.form.action, "preview");
        return pending;
    }
    const retired = await previewBackup("sixth");
    sync(undefined);
    assert.equal(input.disabled, false);
    retired.resolve({ changes: "expired backup" });
    await tick();
    assert.equal(el("restoreSettings").hidden, true);
    assert.equal(el("fileReport").text, "");

    const current = await previewBackup("seventh");
    current.resolve({ changes: "current backup" });
    await tick();
    assert.equal(el("restoreSettings").hidden, false);
    reopen();
    assert.equal(el("restoreSettings").hidden, true);
    assert.equal(el("fileReport").text, "");
}
