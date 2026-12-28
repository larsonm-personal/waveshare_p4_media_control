import { spawn } from "node:child_process";
import { BlockList, isIPv4 } from "node:net";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { once } from "node:events";

export function powershell(script, args = []) {
    return spawn(
        join(process.env.SystemRoot, "System32/WindowsPowerShell/v1.0/powershell.exe"),
        [
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            fileURLToPath(new URL(script, import.meta.url)),
            ...args,
        ],
        { windowsHide: true, stdio: ["pipe", "pipe", "ignore"] },
    );
}

export async function wifi(onLoss) {
    const child = powershell("./wifi.ps1", ["-Watch"]);
    const lines = createInterface({ input: child.stdout, crlfDelay: Infinity });
    let last = Date.now(),
        lease;
    let pending = false;
    const check = () => {
        if (Date.now() - last > 15000) child.kill();
        if (!pending && !child.stdin.destroyed) {
            pending = true;
            child.stdin.write("check\n");
        }
    };
    const timer = setInterval(check, 3000);
    const ready = new Promise((resolve, reject) => {
        lines.on("line", (line) => {
            try {
                const next = JSON.parse(line);
                if (!lease) {
                    lease = next;
                    subnet(lease);
                    resolve(lease);
                }
                for (const key of ["ssid", "ip", "prefix", "category", "index"])
                    if (lease[key] !== next[key]) {
                        child.kill();
                        return;
                    }
                last = Date.now();
                pending = false;
            } catch {
                child.kill();
            }
        });
        child.once("error", reject);
        child.stdin.on("error", () => child.kill());
        child.once("exit", () => {
            clearInterval(timer);
            if (lease) onLoss();
            else reject(Error("Connect one Wi-Fi adapter to run the live puck."));
        });
    });
    check();
    return ready;
}

// Only model the current station's subnet. The guest receives its own
// address and a virtual next hop on the same link.
export function subnet({ ip, prefix, ssid }) {
    if (!isIPv4(ip) || !ssid || !Number.isInteger(prefix) || prefix < 8 || prefix > 30)
        throw Error("Check the Wi-Fi network address and prefix.");
    const lan = new BlockList();
    lan.addSubnet(ip, prefix);
    const allowed = (host) => isIPv4(host) && lan.check(host);
    const number = ip.split(".").reduce((n, v) => n * 256 + Number(v), 0);
    const size = 2 ** (32 - prefix),
        network = number - (number % size);
    const peer = network + (number === network + 1 ? 2 : 1);
    const gateway = [24, 16, 8, 0].map((n) => (peer >>> n) & 255).join(".");
    return { gateway, allowed };
}

export async function share(station) {
    const helper = powershell("./webmin-firewall.ps1", [
        "-Request",
        "-ServerId",
        String(process.pid),
        "-Address",
        station.ip,
        "-Prefix",
        String(station.prefix),
    ]);
    const [code] = await once(helper, "exit");
    if (code !== 0) throw Error("Windows did not open the LAN rule. Webmin is available on this PC.");
}
