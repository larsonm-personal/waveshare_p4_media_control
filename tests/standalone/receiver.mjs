import assert from "node:assert/strict";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";

// Share the Denon parser fixtures. Only the adjustable main zone is generated.
const source = readFileSync(new URL("../../modules/denon/tests/sample.h", import.meta.url), "utf8");
const samples = Object.fromEntries(
    [...source.matchAll(/constexpr char (\w+)\[\] = R"\(([\s\S]*?)\)";/g)].map(([, id, body]) => [id, body]),
);
export async function receiver() {
    const state = {
        input: "BD",
        db: -45,
        mute: false,
        on: true,
        reads: 0,
        writes: [],
        hold: false,
        shortReads: 0,
    };
    const server = createServer(async (req, res) => {
        const path = req.url;
        state.trace?.("headers", path);
        let raw = "";
        for await (const bytes of req) raw += bytes;
        state.trace?.("body", path);
        if (state.offline) return res.destroy();
        if (path === "/goform/Deviceinfo.xml") {
            if (state.truncate) {
                ++state.shortReads;
                res.setHeader("Content-Length", Buffer.byteLength(samples.sources) + 20);
                res.setHeader("Connection", "close");
            }
            return res.end(samples.sources);
        }
        if (path === "/goform/AppCommand0300.xml") {
            state.diagnostics = (state.diagnostics ?? 0) + 1;
            if (state.skipSignal) return res.destroy();
            return res.end(
                samples.info
                    .replace(">PCM<", ">" + (state.codec ?? "PCM") + "<")
                    .replace('name="dyncomp">2', 'name="dyncomp">' + (state.compression ?? 2)),
            );
        }
        if (path === "/goform/AppCommand.xml") {
            if (!raw.includes("GetAllZonePowerStatus")) return res.end(samples.labels);
            ++state.reads;
            if (state.hold)
                await new Promise((resolve) => {
                    state.resume = resolve;
                });
            return res.end(
                `<rx><cmd><zone1>${state.on ? "ON" : "OFF"}</zone1></cmd><cmd><zone1><source>${state.input}</source></zone1></cmd><cmd><zone1><volume>${state.db.toFixed(1)}</volume></zone1></cmd><cmd><zone1>${state.mute ? "on" : "off"}</zone1></cmd><cmd><surround>Stereo</surround></cmd></rx>`,
            );
        }
        assert.equal(req.method, "GET");
        state.writes.push(path);
        if (path.includes("AppVolume.xml?1+")) state.db = Number(path.split("+").at(-1));
        if (path.includes("AppMute.xml?1+")) state.mute = path.endsWith("MuteOn");
        if (path.includes("AppPower.xml?1+")) state.on = path.endsWith("PowerOn");
        if (path.endsWith("SIMPLAY")) state.input = "MPLAY";
        if (path.endsWith("SIBD")) state.input = "BD";
        if (path.includes("PSDRC%20") && !state.ignoreCompression) {
            state.compression = { OFF: 0, LOW: 1, MID: 2, HI: 3, AUTO: 4 }[path.split("%20").at(-1)];
            assert.ok(Number.isInteger(state.compression));
        }
        state.trace?.(state.dropReply ? "drop" : "ack", path);
        if (state.dropReply) return res.destroy();
        return res.end();
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return {
        state,
        target: { host: "127.0.0.1", port: server.address().port },
        close() {
            server.closeAllConnections();
            server.close();
        },
    };
}
