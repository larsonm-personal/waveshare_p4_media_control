/* global api, el, RejectedRequest, report, reviewOnPuck, show, withSetup, write */
/* exported bindFirmware */
"use strict";

// Share the live session, timeout policy and local approval dialog with
// the editors. A block is sent once. Only a receipt advances the cursor.
function bindFirmware() {
    const dialog = el("firmwareDialog"),
        input = el("firmwareInput"),
        begin = el("beginFirmware"),
        done = el("closeFirmware"),
        cancel = el("cancelFirmware"),
        progress = el("uploadProgress");
    const notice = (message, error = false) => report("firmwareMessage", message, error);
    let job;
    const issue = (action, request) => api("firmware", { action, request });
    const version = (image) => image.version + "  /  " + image.build;

    function reset() {
        input.value = "";
        begin.disabled = true;
        show("firmwareFile", false);
        show("firmwareReview", false);
        show("uploadProgress", false);
        show("cancelFirmware", false);
        progress.value = 0;
    }
    async function open() {
        reset();
        done.disabled = true;
        write("installedVersion", "");
        notice("Reading this puck...");
        dialog.showModal();
        try {
            const info = await issue("open");
            if (!info.available) {
                notice("Updates require a signed firmware build.");
                return;
            }
            write(
                "installedVersion",
                "Installed " +
                    version(info.current) +
                    "\n" +
                    info.board +
                    "\n" +
                    info.profile +
                    "  /  " +
                    info.channel,
            );
            show("firmwareFile", true);
            notice("");
            input.onchange = () => {
                const file = input.files[0];
                begin.disabled = !file || file.size < info.min || file.size > info.max;
                notice(
                    file && begin.disabled
                        ? "Check the app file. It must fit in " + info.max + " bytes."
                        : "",
                    Boolean(file) && begin.disabled,
                );
            };
        } catch (error) {
            notice(error.message, true);
        } finally {
            done.disabled = false;
        }
    }

    function compare(review) {
        write("updateKind", review.kind + "  /  " + review.bytes + " bytes");
        write(
            "updateVersions",
            "Current " +
                version(review.current) +
                "\nProposed " +
                version(review.proposed) +
                "\n" +
                review.proposed.built,
        );
        write("updateNote", review.proposed.summary);
        write("updateHash", review.sha256);
        show("firmwareReview", true);
        cancel.textContent = "Cancel installation";
    }

    async function upload(file, receipt, signal) {
        const { request, transfer, block } = receipt;
        if (receipt.offset !== 0 || !Number.isSafeInteger(block) || block <= 0 || !transfer)
            throw Error("Unexpected upload grant.");
        show("uploadProgress", true);
        while (receipt.state === "ready" && receipt.offset < file.size) {
            if (signal.aborted) break;
            const offset = receipt.offset,
                end = Math.min(file.size, offset + block);
            progress.value = Math.floor((offset * 100) / file.size);
            notice("Uploading " + progress.value + "%  /  Keep this page open.");
            try {
                receipt = await api(
                    "firmware-image",
                    { offset, transfer, bytes: file.slice(offset, end) },
                    signal,
                );
            } catch (error) {
                if (signal.aborted) break;
                if (error instanceof RejectedRequest) throw error;
                notice("Checking the last block...");
                receipt = await issue("status", request);
                // The puck can accept Install while the last reply is missing.
                // Follow that decision without reopening review or withdrawing it.
                if (
                    end === file.size &&
                    receipt.request === request &&
                    (receipt.state === "verifying" || receipt.state === "restarting")
                )
                    return receipt;
            }
            if (
                receipt.request !== request ||
                (receipt.state === "ready" &&
                    (receipt.transfer !== transfer || receipt.offset !== end || end === file.size)) ||
                (receipt.state === "review" && end !== file.size) ||
                !["ready", "review", "cancelled", "failed"].includes(receipt.state)
            ) {
                throw Error("Upload stopped. Check the puck before starting again.");
            }
        }
        return receipt;
    }

    async function transfer(file, grant, controller, sha256) {
        // A hidden phone can suspend JavaScript mid-transfer. Release the
        // grant when possible. The puck also has its own expiry deadline.
        const stopIfHidden = () => {
            if (document.hidden) controller.abort();
        };
        document.addEventListener("visibilitychange", stopIfHidden);
        let receipt;
        try {
            stopIfHidden();
            receipt = await upload(file, grant, controller.signal);
            if (
                receipt.state === "review" &&
                (receipt.review?.bytes !== file.size || receipt.review?.sha256 !== sha256)
            )
                throw Error("The puck received a different file. Upload stopped.");
        } catch (error) {
            // Only withdraw the original grant, even after a mismatched reply.
            await issue("cancel", grant.request).catch(() => {});
            throw error;
        } finally {
            document.removeEventListener("visibilitychange", stopIfHidden);
        }
        if (controller.signal.aborted && (receipt.state === "ready" || receipt.state === "review")) {
            const result = await issue("cancel", grant.request);
            if (result.request !== grant.request) throw Error("Update number changed.");
            return result;
        }
        return receipt;
    }

    async function finish(receipt, signal) {
        const { request } = receipt;
        show("uploadProgress", false);
        if (receipt.state === "review") compare(receipt.review);
        let withdrawn = false;
        while (["review", "verifying"].includes(receipt.state)) {
            const verifying = receipt.state === "verifying";
            if (verifying) {
                cancel.hidden = true;
                notice("Checking the signature. Keep power connected. The puck will restart if verified.");
            } else if (!signal.aborted) {
                notice(
                    "Compare the file details on the puck. Tap Install there within " +
                        receipt.seconds +
                        " seconds to verify the signature and restart.",
                );
            }
            await new Promise((resolve) => {
                setTimeout(resolve, 800);
            });
            const withdraw = !verifying && signal.aborted && !withdrawn;
            withdrawn ||= withdraw;
            receipt = await issue(withdraw ? "cancel" : "status", request);
            if (receipt.request !== request) throw Error("Update number changed.");
        }
        if (receipt.state === "restarting") {
            notice("Verified. Sign in after restart and check the installed version.");
        } else if (receipt.state === "cancelled") {
            notice("Cancelled or expired. The current version is unchanged.");
        } else if (receipt.state === "failed") {
            notice(receipt.detail + ". The current version is unchanged.", true);
        } else {
            throw Error("No final receipt. Check the puck before trying again.");
        }
    }

    async function send(file) {
        if (!file || job) return;
        job = new AbortController();
        done.disabled = true;
        reset();
        try {
            // The file is bounded by the puck's slot size. Finish hashing
            // before requesting permission or starting the upload timer.
            notice("Checking the selected file...");
            if (!crypto.subtle) throw Error("Open this page over HTTPS to check the file.");
            const digest = await crypto.subtle.digest("SHA-256", await file.arrayBuffer());
            const sha256 = Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join(
                "",
            );
            let receipt = await reviewOnPuck("firmware", { action: "begin", size: file.size, sha256 }, () =>
                job.abort(),
            );
            if (receipt.state === "ready") {
                cancel.textContent = "Cancel upload";
                cancel.hidden = false;
                cancel.disabled = false;
                receipt = await transfer(file, receipt, job, sha256);
            }
            await finish(receipt, job.signal);
        } catch (error) {
            notice(error.message + " Check the puck for a pending request or restart.", true);
        } finally {
            job = undefined;
            show("cancelFirmware", false);
            show("uploadProgress", false);
            done.disabled = false;
        }
    }

    dialog.oncancel = (event) => {
        if (done.disabled) event.preventDefault();
    };
    done.onclick = () => dialog.close();
    dialog.onclose = reset;
    cancel.onclick = () => {
        cancel.disabled = true;
        job?.abort();
        notice("Waiting for cancellation...");
    };
    begin.onclick = () => withSetup(() => send(input.files[0]));
    el("openFirmware").onclick = () => withSetup(open);
}
