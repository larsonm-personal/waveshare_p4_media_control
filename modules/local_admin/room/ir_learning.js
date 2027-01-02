/* global api, el, show, withSetup, write */
/* exported bindIrLearning */
"use strict";

// Only the puck keeps the answers, captures and current layout. Reopening
// requests the present step. A failed write is never sent a second time.
function bindIrLearning() {
    const dialog = el("irLearning");
    const actions = el("irChoices");
    let visit = 0,
        timer,
        revision,
        writingStep = false;

    function names(values) {
        show("irNames", Boolean(values));
        el("irRemote").value = values?.[0] ?? "";
        el("irButton").value = values?.[1] ?? "";
    }

    function hide() {
        ++visit;
        clearTimeout(timer);
        writingStep = false;
        revision = undefined;
        actions.replaceChildren();
        names(null);
        for (const id of ["irStep", "irDetail", "irHint", "irNotice"]) write(id, "");
        if (dialog.open) dialog.close();
    }

    function render(step) {
        if (!step.active) {
            hide();
            return;
        }
        if (revision === step.revision) {
            // The receiver keeps Back and End active between observations.
            write("irStep", step.title);
            write("irDetail", step.detail);
            write("irHint", step.hint);
            return;
        }
        revision = step.revision;
        write("irStep", step.title);
        write("irDetail", step.detail);
        write("irHint", step.hint);
        names(step.names);
        const buttons = step.choices.map((label, choice) => {
            const button = document.createElement("button");
            button.type = "button";
            button.textContent = label;
            if (label === "End" || label === "Back") button.className = "plain";
            button.onclick = () => {
                const body = { action: "choose", choice, revision: step.revision };
                if (step.names && label === "Review") {
                    body.remote = el("irRemote").value;
                    body.button = el("irButton").value;
                }
                return requestStep(body);
            };
            return button;
        });
        actions.replaceChildren(...buttons);
        el("irStep").focus();
    }

    async function requestStep(body) {
        const writing = body.action !== "status";
        if (!dialog.open || writingStep) return;
        // A user action supersedes an in-flight read, never another action.
        if (writing) ++visit;
        clearTimeout(timer);
        const token = visit;
        writingStep = writing;
        if (writing) {
            write("irNotice", "");
            for (const button of actions.children) button.disabled = true;
        }
        try {
            const step = await api("ir-learning", body);
            if (visit !== token) return;
            if (body.remote !== undefined && step.names) step.names = [body.remote, body.button];
            render(step);
            if (!writing) write("irNotice", "");
        } catch (error) {
            if (visit !== token) return;
            write("irNotice", error.message);
            revision = undefined;
            if (body.action === "open") {
                write("irStep", "IR practice unavailable");
                ++visit;
            }
        } finally {
            if (visit === token && dialog.open) {
                writingStep = false;
                timer = setTimeout(() => requestStep({ action: "status" }), 850);
            }
        }
    }

    el("openIrLearning").onclick = () =>
        withSetup(() => {
            hide();
            dialog.showModal();
            write("irStep", "Opening IR practice...");
            void requestStep({ action: "open" });
        });
    el("hideIrLearning").onclick = hide;
    dialog.oncancel = (event) => {
        event.preventDefault();
        hide();
    };
    return (state) => {
        show("openIrLearning", Boolean(state.irPractice));
        if (!state.pairing && dialog.open) hide();
    };
}
