import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { readBody } from "./body.mjs";

// Share the Denon parser fixtures. Reflect main-zone commands on subsequent reads.
const samples = Object.fromEntries(
    ["sources", "info", "labels"].map((name) => [
        name,
        readFileSync(new URL(`../../rust/clients/denon/fixtures/${name}.xml`, import.meta.url), "utf8"),
    ]),
);
export async function receiver(observe) {
    const state = {
        input: "BD",
        mode: "Stereo",
        dynamicVolume: 1,
        db: -45,
        mute: false,
        on: true,
        reads: 0,
        identifications: 0,
        model: "AVR-X3900H",
        signalXml: samples.info,
        writes: [],
        hold: false,
        shortReads: 0,
        incompleteBodies: 0,
    };
    const server = createServer(async (req, res) => {
        const path = req.url;
        state.trace?.("headers", path);
        const raw = await readBody(req);
        if (raw === undefined) {
            ++state.incompleteBodies;
            return undefined;
        }
        state.trace?.("body", path);
        if (state.offline) return res.destroy();
        if (path === "/goform/Deviceinfo.xml") {
            observe?.("identify");
            ++state.identifications;
            if (state.afterClose) {
                res.setHeader("Connection", "close");
                state.afterClose();
                state.afterClose = undefined;
            }
            if (state.truncate) {
                ++state.shortReads;
                res.setHeader("Content-Length", Buffer.byteLength(samples.sources) + 20);
                res.setHeader("Connection", "close");
            }
            return res.end(samples.sources.replace("AVR-X3900H", state.model));
        }
        if (path === "/goform/AppCommand0300.xml") {
            observe?.("signal");
            state.diagnostics = (state.diagnostics ?? 0) + 1;
            if (state.skipSignal) return res.destroy();
            const duplicate = state.extraCodec ? '<param name="signal">' + state.extraCodec + "</param>" : "";
            return res.end(
                state.signalXml
                    .replace(">PCM</param>", ">" + (state.codec ?? "PCM") + "</param>" + duplicate)
                    .replace('name="dynamicvol">1', 'name="dynamicvol">' + state.dynamicVolume)
                    .replace('name="dyncomp">2', 'name="dyncomp">' + (state.compression ?? 2)),
            );
        }
        if (path === "/goform/AppCommand.xml") {
            observe?.("read");
            if (!raw.includes("GetAllZonePowerStatus")) return res.end(samples.labels);
            ++state.reads;
            // Leave the request open until the client times out.
            if (state.silent) return undefined;
            if (state.hold)
                await new Promise((resolve) => {
                    state.resume = resolve;
                });
            if (state.afterClose) res.setHeader("Connection", "close");
            // A second zone can already be playing the requested source
            // while the main zone is still in standby or starting up.
            const zone = (main, other) =>
                (state.zone2 ? `<zone2>${other}</zone2>` : "") + `<zone1>${main}</zone1>`;
            const values = [
                zone(state.on ? "ON" : "OFF", "ON"),
                zone(`<source>${state.input}</source>`, "<source>BD</source>"),
                zone(`<volume>${state.db.toFixed(1)}</volume>`, "<volume>-21.0</volume>"),
                zone(state.mute ? "on" : "off", "on"),
                `<surround>${state.mode}</surround>`,
            ];
            return res.end(`<rx><cmd>${values.join("</cmd><cmd>")}</cmd></rx>`);
        }
        if (req.method !== "GET") return res.writeHead(405).end();
        if (!observe) state.writes.push(path);
        if (path.includes("AppVolume.xml?1+")) state.db = Number(path.split("+").at(-1));
        if (path.includes("AppMute.xml?1+")) state.mute = path.endsWith("MuteOn");
        if (path.includes("AppPower.xml?1+")) state.on = path.endsWith("PowerOn");
        const input = /[?]SI(MPLAY|BD|TV|BT|SAT(?:%2F|\/)CBL)$/.exec(path);
        if (input) state.input = input[1].replace("%2F", "/");
        const mode = /[?]MS(AUTO|STEREO|DIRECT|PURE%20DIRECT)$/.exec(path);
        if (mode)
            state.mode = { AUTO: "Auto", STEREO: "Stereo", DIRECT: "Direct", "PURE%20DIRECT": "Pure Direct" }[
                mode[1]
            ];
        const volume = /[?]PSDYNVOL%20(OFF|LIT|MED|HEV)$/.exec(path);
        if (volume) state.dynamicVolume = { OFF: 0, LIT: 1, MED: 2, HEV: 3 }[volume[1]];
        if (path.includes("PSDRC%20") && !state.ignoreCompression) {
            const compression = { OFF: 0, LOW: 1, MID: 2, HI: 3, AUTO: 4 }[path.split("%20").at(-1)];
            if (!Number.isInteger(compression)) return res.writeHead(400).end();
            state.compression = compression;
        }
        const intent = input
            ? "input"
            : path.includes("AppVolume.xml?1+")
              ? "volume"
              : path.includes("AppPower.xml?1+")
                ? "power"
                : path.includes("AppMute.xml?1+")
                  ? "mute"
                  : mode
                    ? "mode"
                    : volume
                      ? "dynamicVolume"
                      : "setting";
        const lost = observe?.("control", "puck", intent) === true;
        if (lost) return res.destroy();
        // A trace callback may rearm the next reply. Report a drop only
        // after actually closing this socket without sending an HTTP status.
        if (state.dropReply) {
            res.destroy();
            state.trace?.("drop", path);
            return undefined;
        }
        state.trace?.("ack", path);
        return res.end();
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return {
        state,
        server,
        target: { host: "127.0.0.1", port: server.address().port },
        close() {
            server.closeAllConnections();
            server.close();
        },
    };
}
