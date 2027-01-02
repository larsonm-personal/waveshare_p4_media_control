import { readFileSync } from "node:fs";
import { firmwareTest } from "./firmware.mjs";
import { preferencesTest } from "./preferences.mjs";

const approvals = readFileSync(new URL("../room/preferences.js", import.meta.url), "utf8");
const source = readFileSync(new URL("../room/firmware.js", import.meta.url), "utf8");

await preferencesTest(approvals);
await firmwareTest(approvals, source);
