/* global bindKeyboard, bindLan, bindRoom, bindRoomNetwork, bindWheelEditor, bindWifiEntry, byId, decode */
/* exported bindOta */

// The PC supplies bytes and link events. Approval, verification, boot
// selection, progress and the visible offer all come from the running P4.
function bindOta(send, clock) {
    const panel = byId("ota"),
        file = byId("package"),
        local = byId("localFile");
    const mode = byId("faultMode"),
        upload = byId("upload"),
        unplug = byId("unplug");
    const save = byId("saveFile"),
        offer = byId("offer"),
        progress = byId("otaProgress");
    const paths = ["LAN admin | HTTPS loopback", "USB tool | Framed link", "USB drive | Virtual FAT"];
    const label = ["Upload", "Send file", "Copy to drive"];
    const comparison = byId("comparison");
    const roomPanel = byId("roomPanel"),
        roomNetwork = byId("roomNetwork");
    const heading = document.querySelector("main h2"),
        title = heading.textContent;
    const powerKey = byId("powerKey");
    powerKey.onclick = () => send({ kind: "powerKey" });
    const serial = (line) => send({ kind: "serial", line });
    const room = bindRoom(serial);
    const network = bindRoomNetwork(serial);
    const keyboard = bindKeyboard(serial);
    const lan = bindLan(send, requestSettings, controls, clock);
    const wifi = bindWifiEntry(controls);
    const wheel = bindWheelEditor(controls);
    const rescue = byId("rescue"),
        damage = byId("simulateFailure"),
        restore = byId("restoreSerial");
    const damageCurrent = byId("damageCurrent");
    let stage, path, current, ready, busy, download, pendingBoot, result, lostFinish;
    let currentSlot, damagedSlot, interrupted;
    let restoring = false;

    function recovery(failed) {
        rescue.hidden = !failed && stage !== "menu";
        damage.disabled = !ready || busy;
        damageCurrent.disabled = damage.disabled || !currentSlot;
        restore.hidden = !failed;
        damage.hidden = damageCurrent.hidden = failed;
        byId("rescueNote").textContent = failed
            ? "Restore the bootloader, partition table, slot selection and original signed app. Saved settings stay in flash."
            : "Erase the first sector of one or both virtual apps. Install an update first to give the bootloader a second app to try.";
    }
    function simulateDamage(slot) {
        busy = true;
        damagedSlot = slot;
        stage = panel.dataset.stage = "reset";
        byId("running").textContent = "Booting";
        offer.textContent = "Waiting for the bootloader...";
        byId("restart").disabled = byId("powerCycle").disabled = true;
        byId("boots").click();
        controls();
        send({ kind: "breakBoot", slot });
    }
    damageCurrent.onclick = () => simulateDamage(currentSlot);
    damage.onclick = () => simulateDamage("both");
    restore.onclick = () => {
        reset();
        restoring = true;
        byId("status").textContent = "Restoring flash";
        byId("guide").textContent = "Writing the four serial files and starting the P4...";
        send({ kind: "recover" });
    };

    function preview(data, monitor) {
        // Only display the decoded response. Never extract or compare
        // metadata in the browser, and never render file text as markup.
        if (stage !== "review" || data.verification !== "pending") return;
        const { proposed, current: installed } = data;
        offer.textContent =
            data.kind +
            " | " +
            installed.version +
            " -> " +
            proposed.version +
            " | Compare on the dial before installing.";
        if (path === 0 && lan.outcome) offer.textContent = lan.outcome;
        byId("identity").textContent = [data.product, data.board, data.channel].join(" | ");
        byId("currentVersion").textContent = installed.version;
        byId("currentId").textContent = installed.build;
        byId("currentNote").textContent = installed.summary || "No change summary";
        byId("nextVersion").textContent = proposed.version;
        byId("nextId").textContent = proposed.build;
        byId("changeNote").textContent = proposed.summary || "No change summary";
        const via = monitor ? "Board monitor after eject" : path === 0 ? lan.receipt : "USB review frame";
        byId("receipt").textContent =
            via + " | " + proposed.built + " | " + data.bytes.toLocaleString() + " bytes | File details";
        byId("compatibility").textContent = [
            data.source,
            data.profile,
            "IDF " + proposed.sdk,
            "Layout " + proposed.layout,
            "Settings " + proposed.firstSettings + "-" + proposed.lastSettings,
            "Running build " + installed.built,
        ].join(" | ");
        byId("digest").textContent = data.sha256;
        byId("fileDetails").open = false;
        comparison.hidden = false;
    }

    const ownFile = () => file.value === "local";
    const bundledFile = () => decode("app-" + file.value.replaceAll(".", "-"));
    function source() {
        const own = ownFile();
        local.hidden = !own;
        save.hidden = own;
        if (download) URL.revokeObjectURL(download);
        if (!own) {
            download = URL.createObjectURL(new Blob([bundledFile()]));
            save.href = download;
            save.download = "trial-" + file.value + ".bin";
        }
        controls();
    }
    function requestSettings(message) {
        busy = true;
        controls();
        send(message);
    }
    function controls() {
        panel.hidden = stage === "room";
        powerKey.hidden = roomNetwork.hidden = roomPanel.hidden = !panel.hidden;
        heading.textContent = panel.hidden ? "Simulated room" : title;
        byId("actions").textContent = panel.hidden ? "Equipment" : "Activity";
        recovery(stage === "offline");
        lan.controls(path === 0 ? stage : "", ready && !busy);
        const armed = stage === "armed";
        const drive = path === 2 && armed;
        wifi.controls(drive && !wheel.editing, ready && !busy);
        wheel.controls(drive && !wifi.editing, ready && !busy);
        panel.dataset.editing = String(wifi.editing || wheel.editing);
        const selectable = ["menu", "armed", "failed"].includes(stage) && !busy;
        file.disabled = local.disabled = mode.disabled = !selectable;
        for (const item of mode.options) {
            const available = item.dataset.path === undefined || Number(item.dataset.path) === path;
            item.disabled = !available;
            item.hidden = !available;
            if (selectable && !available && item.selected) mode.value = "normal";
        }
        upload.textContent =
            stage === "copied"
                ? "Eject drive"
                : wheel.editing
                  ? "Save files"
                  : wifi.editing
                    ? "Save file"
                    : label[path] || "Send file";
        upload.disabled =
            !ready ||
            busy ||
            lan.editing ||
            (!armed && stage !== "copied") ||
            (armed && (wheel.editing ? !wheel.count : !wifi.editing && ownFile() && !local.files.length));
        unplug.disabled =
            !ready ||
            !(["armed", "receiving", "copied"].includes(stage) || (stage === "review" && path === 1));
        if (stage !== "review") comparison.hidden = true;
    }
    file.onchange = source;
    local.onchange = controls;
    unplug.onclick = () => serial("unplug");
    byId("ejectEmpty").onclick = () => serial("eject");
    upload.onclick = async () => {
        busy = true;
        controls();
        if (stage === "copied") {
            serial("eject");
            return;
        }
        try {
            if (wheel.editing) {
                send({ kind: "file", bytes: wheel.bytes(), action: "docs" });
                return;
            }
            if (wifi.editing) {
                const bytes = wifi.bytes();
                if (!bytes.length) throw Error("Enter Wi-Fi settings or cancel the edit.");
                send({ kind: "file", bytes, action: "edit" });
                return;
            }
            const fromDisk = ownFile();
            if (fromDisk && local.files[0].size > 6 * 1024 * 1024) throw Error("Choose an app up to 6 MiB.");
            const bytes = fromDisk ? new Uint8Array(await local.files[0].arrayBuffer()) : bundledFile();
            if (!busy || stage !== "armed") return;
            if (!bytes.length) throw Error("The file is empty.");
            if (mode.value === "damaged") bytes[Math.floor(bytes.length / 2)] ^= 1;
            send({ kind: "file", bytes, fault: mode.value });
        } catch (e) {
            offer.textContent = e.message;
            busy = false;
            controls();
        }
    };
    const help = {
        menu: "Tap Open dial to control the simulated room. Use USB drive or LAN admin to edit settings.",
        mounting: "Preparing live settings and read-only templates.",
        wheelReview: "Check the changed groups on the dial. Apply saves them together and restarts the puck.",
        applying: "The P4 is saving the settings to flash.",
        restarting: "Settings saved. Restarting the puck...",
        wifiReview:
            "Review the network name on the dial. Save Wi-Fi encrypts the password for this virtual puck.",
        saving: "The P4 is saving and checking its private settings.",
        opening: "Starting a temporary HTTPS session on the simulated P4.",
        login: "Sign in below. Tap Turn off on the dial to close LAN admin.",
        signingIn: "The P4 is checking the simulated client.",
        loadingSettings: "Reading settings from the puck.",
        checkingSettings: "Checking your settings on the puck.",
        closing: "The P4 is closing LAN admin.",
        armed: "Use the virtual PC below to send a signed app from this build.",
        receiving: "The firmware is receiving the file. Try Disconnect to interrupt it.",
        copied: "Click Eject drive to release the volume to the puck.",
        reading: "Checking the drive for settings changes or a firmware update.",
        review: "Tap Details or turn clockwise to compare file details. Turn back to review. Only the dial can approve.",
        installing: "The P4 is checking the file. Wait for its boot decision.",
        reboot: "Signature accepted. Watch the new app boot from the other slot.",
        boot: "Checking the display, settings and input. Restart now to exercise rollback.",
        failed: "Tap Back on the dial to try again.",
        live: "Tap Stop at the top of the puck to end sharing.",
        room: window.roomPc
            ? "Restart to return to setup. Dial settings are saved. Equipment changes stay in this tab."
            : "Restart or power cycle the puck to return to setup. The room keeps its settings. Reload the tab to start fresh.",
    };

    function booted(version, build, slot, pending) {
        current = version;
        currentSlot = slot;
        if (damagedSlot) {
            if (slot !== damagedSlot)
                result = "Bootloader skipped " + damagedSlot + ". Running " + version + " in " + slot + ".";
            damagedSlot = undefined;
            byId("restart").disabled = false;
        }
        if (interrupted) {
            result = interrupted + ". Running " + version + " in " + slot + ".";
            interrupted = undefined;
        }
        if (restoring) {
            restoring = false;
            result = "Serial recovery complete. Running " + version + " | " + build + " in " + slot + ".";
            byId("restart").disabled = false;
            rescue.open = false;
        }
        if (pending) {
            pendingBoot = { version, slot };
        } else if (pendingBoot) {
            if (slot !== pendingBoot.slot)
                result =
                    "Rolled back from " + pendingBoot.version + ". Running " + version + " in " + slot + ".";
            pendingBoot = undefined;
        }
        byId("running").textContent = version + " | " + build + " | " + slot + (pending ? " | pending" : "");
        byId("build").textContent = build;
    }

    function stageMessage() {
        if (path === 0) {
            const message = lan.message(stage);
            if (message) return message;
        }
        if (stage === "menu") {
            if (result) return result;
            return window.roomPc
                ? "Tap Open dial to try the room. Use test credentials only inside the P4."
                : "Use samples from this simulator build. Reload the page for a fresh board.";
        }
        if (stage === "armed") {
            if (path === 2)
                return "Only the dial can approve changes. Ejecting without edits keeps your settings.";
            return "Choose a bundled trial or a local .bin file. The PC never selects a boot slot.";
        }
        if (stage === "reboot" && lostFinish)
            return "No final USB reply. Check the running build after restart before retrying.";
        if (stage === "boot") return "New app started. Waiting for local checks...";
        return help[stage] || stage;
    }

    function changeStage(next, transport) {
        busy = false;
        stage = panel.dataset.stage = next;
        path = transport === undefined ? undefined : Number(transport);
        byId("transport").textContent = stage === "live" ? "Webmin | Live" : paths[path] || "Virtual PC";
        if (stage === "room" && byId("boots").getAttribute("aria-pressed") === "true")
            byId("actions").click();
        if (stage === "armed" || stage === "login") {
            lostFinish = false;
            result = "";
        }
        if (stage === "menu") {
            // A fast FAT mount can publish files before LVGL paints "mounting".
            wheel.clear();
            file.value = current === "1.1.0" ? "1.0.0" : "1.1.0";
            mode.value = "normal";
            source();
        }
        if (["armed", "menu", "receiving", "reading"].includes(stage)) progress.value = 0;
        offer.textContent = stageMessage();
    }

    function reset() {
        room.reset();
        keyboard.reset();
        network.reset();
        wheel.clear();
        stage = panel.dataset.stage = "reset";
        restoring = lostFinish = busy = false;
        currentSlot = damagedSlot = interrupted = undefined;
        result = "";
        ready = false;
        path = undefined;
        progress.value = 0;
        byId("transport").textContent = "Virtual PC";
        byId("running").textContent = "Booting";
        offer.textContent = "Waiting for the P4...";
        controls();
    }
    source();
    return {
        bootFailed() {
            stage = panel.dataset.stage = "offline";
            ready = busy = false;
            byId("running").textContent = "No bootable slot";
            byId("build").textContent = "Unavailable";
            offer.textContent = "The bootloader rejected both apps. The serial log shows each attempt.";
            rescue.open = true;
            controls();
        },
        reset,
        enable(value) {
            if (value !== ready) {
                ready = value;
                controls();
            }
            room.enable(ready && stage === "room");
            const keyboardVisible = stage === "room" || stage === "live";
            byId("keyboardPanel").hidden = !keyboardVisible;
            keyboard.enable(ready && keyboardVisible);
            roomNetwork.inert = !ready;
            powerKey.disabled = !ready;
        },
        get guide() {
            if (stage === "room") return network.guide || room.guide || help.room;
            if (path === 2 && stage === "armed" && wheel.editing)
                return "Edit one or more live files. Save files, eject the drive, then review on the puck.";
            if (path === 2 && stage === "armed")
                return wifi.editing
                    ? "Fill in the template, save the file, then eject the drive."
                    : "Choose Edit settings, Edit Wi-Fi or copy a signed app. Then eject the drive.";
            if (stage === "armed" && path === 0)
                return lan.editing
                    ? "Edit your settings below. Review the change on the dial before saving."
                    : "Choose View only or Allow control on the puck to share it here.";
            return help[stage] || "Booting from the current flash...";
        },
        line(value) {
            if (value.startsWith("KBD ")) {
                keyboard.line(value);
                return true;
            }
            if (!value.startsWith("OTA ")) return room.line(value);
            if (value.startsWith("OTA live ")) {
                if (stage === "live") lan.live(JSON.parse(value.slice(9)));
                return true;
            }
            if (value.startsWith("OTA frame ")) return true;
            if (/^OTA (dial|draft|display|pages|scenes|room|ha|ha-search|ha-check) /.test(value)) {
                const start = value.indexOf(" ", 4);
                lan.openSettings(value.slice(4, start), JSON.parse(value.slice(start + 1)));
                return true;
            }
            if (value.startsWith("OTA doc ")) {
                wheel.add(value);
                return true;
            }
            const [, event, a, b, c, d] = value.split(" ");
            if (event === "theme") {
                // The running image supplies the same declarations as GET /webmin.css.
                if (/^(--[a-z-]+:(#[0-9A-F]{6}|\d+px);)+$/.test(a)) panel.style.cssText = a;
                return true;
            }
            if (event === "HTTPS" && a === "style") return true;
            if (lan.event(event, a, b)) return true;
            if (event === "station" || event === "switches" || event === "linked") network.update(event, a);
            if (event === "fault" && a === "touch") {
                byId("boots").click();
                interrupted = "Touch controller disconnected for one boot";
                offer.textContent = interrupted + ". Waiting for the P4...";
            } else if (event === "reset" || event === "power") {
                room.reset();
                keyboard.reset();
                network.reset();
                if (event === "power") {
                    byId("boots").click();
                    interrupted = "Power cut " + value.slice("OTA power cut ".length);
                }
                busy = false;
                stage = panel.dataset.stage = "reset";
                progress.value = 0;
                offer.textContent =
                    event === "power"
                        ? "Power cut. Waiting for the bootloader..."
                        : "Restarting on virtual flash...";
            } else if (event === "boot") {
                booted(a, b, c, d === "pending=1");
            } else if (event === "confirmed") {
                result = lostFinish
                    ? "Final USB reply lost. Board monitor confirmed build " +
                      byId("build").textContent +
                      " in " +
                      a +
                      "."
                    : "Local checks passed. Version " + current + " confirmed in " + a + ".";
                pendingBoot = undefined;
                byId("running").textContent = byId("running").textContent.replace(
                    " | pending",
                    " | confirmed",
                );
            } else if (event === "equipment" && a === "restored") {
                result ||= "Simulated equipment retained. Open dial to check the room.";
            } else if (event === "wheel" && a === "restored") {
                result ||= "Saved wheel settings loaded.";
            } else if (event === "wheel" && a === "cleared") {
                result = "Restored factory settings.";
            } else if (event === "wheel" && a === "invalid") {
                result = "Saved wheel unavailable. Running with factory settings.";
            } else if (event === "WiFi" && a === "restored") {
                // Keep the bootloader's rollback or recovery result visible.
                result ||= "Saved Wi-Fi settings unlocked on restart. Radio connection is simulated.";
            } else if (event === "WiFi" && a === "invalid") {
                result = "Saved Wi-Fi settings could not be unlocked. Use USB drive to enter new settings.";
            } else if (event === "WiFi" && a === "saved") {
                result = "Wi-Fi saved with device encryption. The blank template is back on the drive.";
            } else if (event === "LAN" && a === "changed") {
                result =
                    "Network changed. Access closed. Reopen LAN admin on the dial to restore the test network.";
            } else if (event === "LAN" && a === "expired") {
                result = "LAN admin expired. Tap LAN admin to open a new session.";
            } else if (event === "USB" && a === "FINISH" && b === "lost") {
                lostFinish = true;
            } else if (event === "state") {
                changeStage(a, b);
            } else if (event === "error") {
                // A library diagnostic can share a serial line with the preceding state.
                stage = panel.dataset.stage = "failed";
                busy = false;
                offer.textContent = value.slice(10) + ". " + help.failed;
            } else if (event === "progress") progress.value = Number(a);
            else if (event === "preview" || event === "monitor") {
                try {
                    preview(JSON.parse(value.slice(12)), event === "monitor");
                } catch {
                    offer.textContent = "Incomplete reply. Review the file on the dial.";
                }
                // Keep the structured record out of the user-facing activity log.
                return false;
            }
            controls();
            return false;
        },
    };
}
