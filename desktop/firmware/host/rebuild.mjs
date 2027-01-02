// A cold virtual launch can find an older Wi-Fi-only live image. Use
// the same cached ESP-IDF installation as the live source watcher.
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { rebuildFirmware } from "./watch.mjs";
const root = fileURLToPath(new URL("../../../", import.meta.url));
await rebuildFirmware(root, join(root, "build/emulator"));
