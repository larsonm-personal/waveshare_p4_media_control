// Opt-in real touch and layout regression. The fast DOM tests remain independent.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { phoneRoom } from "./phone_room.mjs";

const { values } = parseArgs({ options: { packed: { type: "string" }, screenshot: { type: "string" } } });
async function launch() {
    try {
        const { chromium } = createRequire(import.meta.url)("playwright");
        return await chromium.launch({ executablePath: process.env.PUCK_CHROME });
    } catch (cause) {
        throw Error(
            "Phone check unavailable. Install Playwright and its Chromium browser or set PUCK_CHROME. See modules/local_admin/README.md.",
            { cause },
        );
    }
}

async function journey(page, room) {
    const find = (selector) => page.locator(selector);
    const visible = (selector) => find(selector).waitFor({ state: "visible" });
    const gone = (selector) => find(selector).waitFor({ state: "hidden" });
    async function fits() {
        for (const panel of await find("html,dialog[open]").all()) {
            const extra = await panel.evaluate((e) => e.scrollWidth - e.clientWidth);
            assert.ok(extra <= 1, "horizontal overflow by " + extra + " px");
        }
    }

    // Check before tapping so Playwright cannot silently scroll an
    // initially offscreen navigation bar into view for us.
    async function target(selector, scroll = false) {
        const item = find(selector);
        await item.waitFor({ state: "visible" });
        if (scroll) await item.evaluate((e) => e.scrollIntoView({ block: "center", behavior: "instant" }));
        const rect = await item.boundingBox();
        const { width, height } = page.viewportSize();
        assert.ok(
            rect.width >= 44 && rect.height >= 44,
            selector + " target too small " + JSON.stringify(rect),
        );
        assert.ok(
            rect.x >= 0 &&
                rect.y >= 0 &&
                rect.x + rect.width <= width + 1 &&
                rect.y + rect.height <= height + 1,
            selector + " outside viewport " + JSON.stringify(rect),
        );
        const hit = await item.evaluate((e) => {
            const r = e.getBoundingClientRect();
            return e.contains(e.ownerDocument.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
        });
        assert.ok(hit, selector + " covered at tap point");
        return item;
    }
    async function tap(selector, scroll = false) {
        const item = await target(selector, scroll);
        await item.tap();
    }
    async function tab(name, scroll = false) {
        const selector = "[data-page=" + name + "]";
        await tap(selector, scroll);
        await visible(selector + "[aria-pressed=true]");
        assert.equal(room.inputs.at(-1)?.page, name);
    }
    await page.goto(room.origin);
    await visible("#dialPreview svg circle");
    await fits();
    const dial = await target("#dialPreview");
    const bounds = await dial.boundingBox();
    assert.ok(bounds.width >= 260 && bounds.y < 300, "dial displaced or too small " + JSON.stringify(bounds));
    let edge = 0;
    for (const name of ["home", "scenes", "keypad", "settings"]) {
        const item = await target("[data-page=" + name + "]");
        const tabBox = await item.boundingBox();
        assert.ok(
            tabBox.x >= edge && tabBox.y >= bounds.y + bounds.height,
            name + " tab overlaps another control",
        );
        edge = tabBox.x + tabBox.width;
    }
    await tab("scenes");
    await tab("home");

    await page.setViewportSize({ width: 320, height: 480 });
    room.focusShield("81");
    await visible("#shieldKeyboard");
    assert.match(await find("#textDestination").textContent(), /verylongsearchpackagename/);
    await fits();
    const draft = await target("#shieldDraft", true);
    await draft.fill("Old search");
    const latest = room.focusShield("82");
    await find("#textFeedback").filter({ hasText: "Draft cleared" }).waitFor();
    assert.equal(await draft.inputValue(), "");
    await draft.fill("\u00e9".repeat(49));
    assert.ok(await find("#sendShieldText").isDisabled());
    await draft.fill("Blue sky");
    await draft.press("Enter");
    assert.deepEqual(room.edits, []);
    await tap("#sendShieldText", true);
    await find("#textFeedback").filter({ hasText: "Sent to Shield" }).waitFor();
    assert.deepEqual(room.edits, [{ ...latest, text: "Blue sky" }]);
    assert.equal(await draft.inputValue(), "");
    await gone("#shieldKeyboard");
    await tap("#denonRecording > summary", true);
    await tap("#recordReview", true);
    await tap("#recordingReview details summary", true);
    await fits();
    const entry = await target("#recordingRows input", true);
    const note = "INFO level=35 | codec=PCM | channels=FR,FL | hdr_in=SDR | hdr_out=HDR10";
    await entry.fill(note);
    await find("#infoResult1")
        .filter({
            hasText:
                "level matches / codec matches / channels matches / hdr_in differs (receiver HDR10) / hdr_out unavailable",
        })
        .waitFor();
    await fits();
    const [notes] = await Promise.all([page.waitForEvent("download"), tap("#recordNotes", true)]);
    assert.equal(notes.suggestedFilename(), "denon-notes.local.json");
    let content = "";
    for await (const part of await notes.createReadStream()) content += part;
    assert.deepEqual(JSON.parse(content).notes, [{ reading: 1, at_ms: 1200, note }]);
    room.replaceRecording();
    await visible("#recordReview");
    await gone("#recordingReview");
    assert.equal(await find("#recordingRows input").count(), 0);
    await tap("#recordReview", true);
    await visible("#recordingRows input");
    assert.equal(await find("#recordingRows input").inputValue(), "");
    await tap("#denonRecording > summary", true);
    // Two channels differ only at the end of a long ID. Review the saved
    // links without starting discovery, opening a draft or sending a command.
    const plug = "switch.listening_room_dual_channel_power_outlet_";
    const links = { sub_a: plug + "1", sub_b: plug + "2" };
    const times = {
        sub_a: { age_ms: 1250, read_ms: 24 },
        sub_b: { age_ms: 100, read_ms: 1104 },
    };
    room.savedChannels(links, "reporting", times);
    await find("#savedChannels code").first().waitFor({ state: "attached" });
    await tap("#haSetup > summary", true);
    await visible("#savedLinks");
    const channels = find("#savedChannels li");
    assert.deepEqual(await channels.locator("code").allTextContents(), Object.values(links));
    assert.match(await channels.first().textContent(), /Front sub \| sub_a/);
    assert.deepEqual(await channels.locator("strong").allTextContents(), ["on", "off"]);
    const timing = channels.locator("small");
    assert.deepEqual(await timing.allTextContents(), [
        "Reply age 1.3 s | Read took 24 ms",
        "Reply age 0.1 s | Read took 1104 ms",
    ]);
    await fits();
    const firstID = await channels.first().locator("code").elementHandle();
    room.savedChannels(links, "reporting", { ...times, sub_b: { age_ms: 500, read_ms: 37 } });
    await timing.last().filter({ hasText: "Read took 37 ms" }).waitFor();
    assert.ok(await firstID.evaluate((node) => node.isConnected), "Updating age replaced the selected ID");
    room.savedChannels(links, "reporting", { sub_b: times.sub_b });
    await channels.first().filter({ hasText: "Expired" }).waitFor();
    assert.deepEqual(await timing.allTextContents(), ["Reply age 0.1 s | Read took 1104 ms"]);
    room.savedChannels(links, "stale", times);
    await channels.last().filter({ hasText: "Expired" }).waitFor();
    assert.deepEqual(await channels.locator("strong").allTextContents(), ["Expired", "Expired"]);
    assert.equal(await timing.count(), 0);
    room.savedChannels({ sub_a: links.sub_b, sub_b: links.sub_a }, "reporting", times);
    await channels.first().filter({ hasText: links.sub_b }).waitFor();
    assert.deepEqual(await channels.locator("strong").allTextContents(), ["on", "off"]);
    await tap("#haSetup > summary", true);
    // Hold a restore preview across two visits to settings. Only the
    // file selected on the next visit may reach the review button.
    await tap("#roomTools", true);
    await tap("#puckSettings", true);
    await visible("#preferences[open]");
    await tap("#backupSettings > summary", true);
    const selectBackup = (changes) =>
        find("#backupFile").setInputFiles({
            name: "room.json",
            mimeType: "application/json",
            buffer: Buffer.from(JSON.stringify({ changes })),
        });
    const checking = page.waitForRequest(
        (request) =>
            request.url().endsWith("/api/configuration") && request.postDataJSON().action === "preview",
    );
    await selectBackup("old room");
    await checking;
    await tap("#closeSettings", true);
    await gone("#preferences");
    await tap("#puckSettings", true);
    await visible("#preferences[open]");
    assert.ok(await find("#backupFile").isEnabled());
    await selectBackup("new room");
    await find("#fileReport").filter({ hasText: "new room" }).waitFor();
    const returned = page.waitForResponse((response) => response.url().endsWith("/api/configuration"));
    room.oldPreview.resolve();
    await (await returned).finished();
    await target("#restoreSettings", true);
    assert.match(await find("#fileReport").textContent(), /new room/);
    assert.deepEqual(room.settings, ["open", "preview", "open", "preview"]);
    await fits();
    await tap("#closeSettings", true);
    await gone("#preferences");
    await tap("#endPairing", true);
    await gone("#endPairing");
    assert.equal(await channels.count(), 0, "Locking setup retained private channel IDs");
    await tap("#puckSettings", true);
    await tap("#editDisplay", true);
    await visible("#pairNotice[open]");
    await fits();
    await (await target("#pairPassword", true)).fill("simulated");
    const submitted = page.waitForRequest("**/api/allow-pairing");
    await tap("#pairSession button[type=submit]", true);
    await submitted;
    assert.equal(await find("#cancelPairing").textContent(), "Skip action");
    await tap("#cancelPairing", true);
    await gone("#pairNotice");
    await tap("#editScenes", true);
    await visible("#pairNotice[open]");
    const unlocked = page.waitForResponse("**/api/allow-pairing");
    room.unlock.resolve();
    await (await unlocked).finished();
    await visible("#pairSession button[type=submit]:enabled");
    assert.equal(await find("#pairPassword").inputValue(), "");
    assert.deepEqual(
        room.settings,
        ["open", "preview", "open", "preview"],
        "old unlock started a new editor",
    );
    assert.equal(await find("#cancelPairing").textContent(), "Cancel");
    await tap("#cancelPairing", true);
    await gone("#pairNotice");
    await tap("#closeSettings", true);
    await gone("#preferences");
    await visible("#endPairing");
    await tap("#roomTools", true);
    await tap("#endPairing", true);
    await gone("#endPairing");
    await tap("#openGuide", true);
    await visible("#pairNotice[open]");
    await find("#pairPassword").fill("rejected");
    await tap("#pairSession button[type=submit]", true);
    await find("#pairResult").filter({ hasText: "Check your password" }).waitFor();
    assert.equal(await find("#pairPassword").inputValue(), "");
    assert.equal(await find("#cancelPairing").textContent(), "Cancel");
    await gone("#roomGuide");
    await find("#pairPassword").fill("simulated");
    await tap("#pairSession button[type=submit]", true);
    await gone("#pairNotice");
    await visible("#roomGuide[open]");
    await fits();
    await target("#guideClose");
    await tap("#guideChoose label:has(#guideAssistant)", true);
    assert.ok(await find("#guideAssistant").isChecked(), "setup choice did not receive the tap");
    await target("#guideNext", true);
    assert.ok(await find("#roomGuide").evaluate((e) => e.scrollTop > 0), "short guide did not scroll");
    await tap("#guideClose", true);
    await gone("#roomGuide");
    assert.equal(
        await find("#openGuide").evaluate((e) => e === e.ownerDocument.activeElement),
        true,
        "guide focus return",
    );
    await tap("#routeCheck summary", true);
    await target("#routePlan", true);
    await find("#routePlan").selectOption("receiver-on");
    await tap("#routeMark", true);
    await visible("#routeMarks");
    await fits();
    await target("#routeDark", true);
    await tap("#routeStable", true);
    await find("#routeProgress").filter({ hasText: "Stable picture noted." }).waitFor();
    assert.match(await find("#routeHint").textContent(), /puck.*0\.825 s.*Standby/);
    await fits();
    const [saved] = await Promise.all([page.waitForEvent("download"), tap("#routeSave", true)]);
    assert.equal(saved.suggestedFilename(), "room-routes.local.json");
    const stream = await saved.createReadStream();
    let text = "";
    for await (const part of stream) text += part;
    const report = JSON.parse(text);
    assert.equal(report.plan, "receiver-on");
    assert.equal(report.timeline.events[0].observed, "stable");
    assert.equal(report.timeline.tv_gap.previous_on, false);
    assert.equal(report.tvGap, undefined);
    assert.equal(report.latest.tv.on, true);
    await tap("#routeReset", true);
    await gone("#routeMarks");
    await find("#routePlan").selectOption("shield-wake");
    await visible("#routeShield");
    await find("#routeNetwork").selectOption("wifi");
    await find("#routeMethod").selectOption("cli");
    await find("#routeButtons").selectOption("on");
    await fits();
    await tap("#routeMark", true);
    await visible("#routeMarks");
    assert.ok(await find("#routeMethod").isDisabled());
    const [wake] = await Promise.all([page.waitForEvent("download"), tap("#routeSave", true)]);
    let trial = "";
    for await (const part of await wake.createReadStream()) trial += part;
    assert.deepEqual(JSON.parse(trial).shieldTrial, {
        network: "wifi",
        method: "cli",
        simplifiedWakeButtons: "on",
    });
    await tap("#routeReset", true);
    await gone("#routeMarks");
    assert.equal(await find("#routeNetwork").inputValue(), "unknown");
    await find("#routePlan").selectOption("captions");
    await gone("#routeShield");
    await tap("#routeMark", true);
    await visible("#routeVisible");
    await fits();
    await tap("#routeAbsent", true);
    await find("#routeProgress").filter({ hasText: "Recorded no visible subtitles." }).waitFor();
    await tap("#routeVisible", true);
    await find("#routeProgress").filter({ hasText: "Recorded visible subtitles." }).waitFor();
    const [captions] = await Promise.all([page.waitForEvent("download"), tap("#routeSave", true)]);
    let capture = "";
    for await (const part of await captions.createReadStream()) capture += part;
    const evidence = JSON.parse(capture);
    assert.equal(evidence.plan, "captions");
    assert.deepEqual(
        evidence.timeline.events.map((e) => e.observed),
        ["no_captions_visible", "captions_visible"],
    );
    await tap("#routeReset", true);
    await gone("#routeMarks");
    await tap("#routeCheck summary", true);
    await tap("#pictureCheck > summary", true);
    await find("#pictureSignal").selectOption("SDR");
    await tap("#pictureRead", true);
    await find("#pictureRead").filter({ hasText: "Read change" }).waitFor();
    await fits();
    const table = await find("#pictureRows").innerText();
    for (const label of ["Picture preset", "De-Blur", "De-Judder", "Not reported"])
        assert.ok(table.includes(label));
    assert.match(await find("#pictureRoute").innerText(), /HDMI in 2160p HDR10/);
    await tap("#pictureRead", true);
    await find("#pictureStatus").filter({ hasText: "preset changed" }).waitFor();
    assert.equal(await find("#pictureRead").textContent(), "Read change");
    await tap("#pictureRead", true);
    await find("#pictureRead").filter({ hasText: "Check restore" }).waitFor();
    await tap("#pictureRead", true);
    await find("#pictureStatus").filter({ hasText: "De-Blur changed and returned" }).waitFor();
    const [pictureFile] = await Promise.all([page.waitForEvent("download"), tap("#pictureSave", true)]);
    let source = "";
    for await (const part of await pictureFile.createReadStream()) source += part;
    const comparison = JSON.parse(source);
    assert.equal(comparison.write_tested, false);
    assert.equal(comparison.signal_on_tv, "SDR");
    assert.deepEqual(
        comparison.readings.map((r) => [r.checked, r.step, r.settings.truMotionBlur.value]),
        [
            [40, "original", 3],
            [42, "changed", 5],
            [43, "restored", 3],
        ],
    );
    await tap("#pictureReset", true);
    await gone("#pictureResults");
    await tap("#pictureCheck > summary", true);
    assert.equal(room.inputs.length, 2, "Comparison sent a control");
    for (const name of ["receiver", "shield", "ha"]) await target("#" + name + "Setup > summary", true);
    await tap("#tvSetup > summary", true);
    await fits();
    for (const accept of [false, true]) {
        const choice = page.waitForEvent("dialog").then(async (dialog) => {
            const message = dialog.message();
            if (accept) await dialog.accept();
            else await dialog.dismiss();
            assert.match(message, /LG TV at 192\.0\.2\.20/);
        });
        await Promise.all([choice, tap("#forgetTv", true)]);
        if (!accept) assert.deepEqual(room.removals, []);
    }
    await find("#tvResult").filter({ hasText: "Setup changed." }).waitFor();
    assert.deepEqual(room.removals, [{ device: "tv", revision: "one" }]);
    await target("#forgetTv", true);
    await tap("#tvSetup > summary", true);
    await tab("settings", true);

    await page.setViewportSize({ width: 720, height: 390 });
    await fits();
    await tab("home", true);
    const left = await find("#dialPreview").boundingBox();
    const right = await find("#pages").boundingBox();
    assert.ok(left.x + left.width <= right.x, "landscape tabs overlap the dial");
    assert.deepEqual(
        room.inputs.map((input) => input.page),
        ["scenes", "home", "settings", "home"],
    );
    await target("#openHandsets", true);
    const position = await page.evaluate(() => globalThis.scrollY);
    await Promise.all([page.waitForRequest("**/api/remote-view"), tap("#openHandsets")]);
    await visible("#handsetDialog[open] #handsetLoading");
    await tap("#closeHandsets");
    await gone("#handsetDialog");
    assert.equal(room.downloads, 1);
    room.artwork.resolve();
    // The option is installed by the real download completion callback,
    // even when the visit has already been cancelled.
    await find("#handsetDevice option").waitFor({ state: "attached" });
    assert.equal(await find("#handsetDialog").isVisible(), false);
    assert.equal(await page.evaluate(() => globalThis.scrollY), position);
    assert.equal(room.inputs.length, 4);

    await tap("#openHandsets");
    await visible("#handsetFace polygon.key:first-of-type");
    await fits();
    await target("#closeHandsets");
    const scroll = find("#handsetScroll");
    await scroll.evaluate((e) => {
        e.scrollTop = 360;
    });
    await tap("#closeHandsets");
    await gone("#handsetDialog");
    assert.equal(room.inputs.length, 4);
    await tap("#openHandsets");
    await visible("#handsetWindow");
    assert.ok(Math.abs((await scroll.evaluate((e) => e.scrollTop)) - 360) <= 1, "lost handset scroll");
    const back = "#handsetFace polygon.key:nth-of-type(2)";
    // Match the newly centered Back key so an earlier Close flush cannot satisfy this wait.
    // This also lets the real momentum guard finish before the new touch.
    await Promise.all([
        page.waitForResponse(
            (r) => r.url().endsWith("/api/remote-position") && r.request().postDataJSON().view.y > 0.5,
        ),
        target(back, true),
    ]);
    await Promise.all([page.waitForResponse("**/api/input"), tap(back)]);
    assert.equal(room.inputs.length, 5);
    const { handset, x, y } = room.inputs.at(-1);
    assert.equal(handset, "tv");
    assert.ok(x >= 100 && x <= 220 && y >= 750 && y <= 830, "wrong handset key");
    await tap("#closeHandsets");
    await gone("#handsetDialog");
    assert.equal(room.inputs.length, 5);
    assert.equal(room.downloads, 1);
    assert.deepEqual(room.errors, []);
}

const browser = await launch();
try {
    const page = await browser.newPage({
        viewport: { width: 360, height: 740 },
        isMobile: true,
        hasTouch: true,
        serviceWorkers: "block",
    });
    page.setDefaultTimeout(4000);
    const room = await phoneRoom(page, values.packed);
    try {
        await journey(page, room);
        if (values.screenshot) await page.screenshot({ path: values.screenshot });
        console.log(
            "Passed phone navigation, Shield edits, INFO notes, backup replacement, dismissed unlock, short setup, route report, delayed artwork, scroll restoration and one TV Back.",
        );
    } catch (error) {
        const path = values.screenshot ?? join(tmpdir(), "puck-phone-" + process.pid + ".png");
        console.error(room.errors);
        await page.screenshot({ path }).then(
            () => console.error("Failure viewport", path),
            () => {},
        );
        throw error;
    } finally {
        room.artwork.resolve();
        room.unlock.resolve();
        room.oldPreview.resolve();
    }
} finally {
    await browser.close();
}
