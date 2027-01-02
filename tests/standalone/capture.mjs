// Save the identifier returned by Start, just as the submitting tab
// does. Reading the latest ID before Discard could target another run.
export function captureActions(room) {
    let id;
    return async (action) => {
        const start = action === "start" || action === "start-heos";
        const result = await room.api("denon-recording", start ? { action } : { action, id });
        if (start) id = result.id;
        return result;
    };
}
