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
    const bind = runInNewContext(source + "\n;bindEditor", {
        el,
        TextDecoder,
        withSetup: (task) => task(),
        bindFirmware() {},
        dialPreview: () => ({ close() {} }),
        settingsEditor: () => ({ open: (name) => opens.push(name), close() {} }),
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
    bind();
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
    calls[6].resolve({ revision: "new" });
    await tick();
    calls[7].resolve({ changes: "the new display" });
    await tick();
    assert.equal(el("restoreSettings").hidden, false);
    assert.match(el("fileReport").text, /the new display/);
    assert.equal(input.disabled, false);
    reopen();
    assert.equal(el("restoreSettings").hidden, true);
    assert.equal(el("fileReport").text, "");
    assert.equal(calls.length, 8);
}
