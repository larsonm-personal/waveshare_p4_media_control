// A simulated service can go down between the headers and the final byte.
// Only a reset of an incomplete request is expected. Never give a partial
// XML or JSON prefix to the equipment handler.
export async function readBody(request) {
    const chunks = [];
    try {
        for await (const chunk of request) chunks.push(chunk);
    } catch (error) {
        if (error.code === "ECONNRESET" && request.destroyed && !request.complete) return undefined;
        throw error;
    }
    return Buffer.concat(chunks).toString("utf8");
}
