import { flashLayout } from "./recovery.mjs";
// Read the four separate serial files on the build host. The simulator
// already embeds those bytes, so the offline page only needs their ranges.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

export function serialPlan(folder, merged, app = "media_puck.bin") {
    const lines = readFileSync(resolve(folder, "flash_args"), "utf8").trim().split(/\r?\n/).slice(1);
    const parts = [
        [0x2000, 0x8000, "bootloader/bootloader.bin"],
        [0x8000, 0x9000, "partition_table/partition-table.bin"],
        [0x1d000, 0x1f000, "ota_data_initial.bin"],
        [0x20000, flashLayout.second, "media_puck.bin"],
    ];
    if (lines.length !== parts.length) throw Error("Unexpected serial file count");
    return parts.map(([start, limit, name], i) => {
        const [addr, file] = lines[i].trim().split(/\s+/);
        if (Number(addr) !== start || file !== name) throw Error("Unexpected serial layout");
        const bytes = readFileSync(resolve(folder, name === "media_puck.bin" ? app : name));
        const end = start + bytes.length;
        if (!bytes.length || end > limit || !bytes.equals(merged.subarray(start, end)))
            throw Error("Serial image differs from " + name);
        return [start, end];
    });
}
