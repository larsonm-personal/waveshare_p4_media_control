/* exported buttonEdits, keypadEdits */
"use strict";

// A button's action and learned command go together. Keep the saved room
// untouched so it can still detect a concurrent edit when the draft is saved.
function buttonEdits(draft, saved) {
    if (saved?.profile !== draft.profile || saved.revision !== draft.revision) saved = undefined;

    function previous(id) {
        const binding = saved?.overrides?.[id];
        const command = saved?.ir?.commands[id];
        if (
            command === draft.ir?.commands[id] &&
            JSON.stringify(binding) === JSON.stringify(draft.overrides?.[id])
        )
            return null;

        // The destination and device are shared across the whole handset.
        // Undoing one key must not redirect other keys or transplant an IR name.
        const differentRoute =
            command &&
            (saved.ir.destination !== draft.ir?.destination || saved.ir.device !== draft.ir?.device);
        return { binding, command, requiredRoute: differentRoute ? saved.ir : null };
    }

    function assign(id, binding) {
        if (binding) {
            draft.overrides ??= {};
            draft.overrides[id] = binding;
        } else if (draft.overrides) {
            delete draft.overrides[id];
            if (!Object.keys(draft.overrides).length) delete draft.overrides;
        }
        // A replacement action never inherits the preceding action's IR backup.
        if (draft.ir) delete draft.ir.commands[id];
    }

    function undo(id) {
        const last = previous(id);
        if (!last || last.requiredRoute) return;
        assign(id, structuredClone(last.binding));
        if (last.command) draft.ir.commands[id] = last.command;
    }

    return { previous, assign, undo };
}

// An IR keypad has no underlying handset bindings. A learned key name belongs
// to a single device on a single emitter. Keep other drafts until Save or Cancel.
function keypadEdits(route, saved) {
    const drafts = new Map();
    const source = (ir) => JSON.stringify([ir.destination, ir.device]);
    let target = source(route);

    function switchDevice() {
        const next = source(route);
        if (next === target) return false;
        drafts.set(target, route.commands);
        target = next;
        route.commands = drafts.get(target) ?? {};
        return true;
    }

    function savedCommand(key) {
        return saved && source(saved) === target ? saved.commands[key] : undefined;
    }

    function undo(key) {
        const previous = savedCommand(key);
        if (previous) route.commands[key] = previous;
        else delete route.commands[key];
    }

    return { switchDevice, changed: (key) => route.commands[key] !== savedCommand(key), undo };
}
