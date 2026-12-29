"""Run the optional display trace, independently of the six quick benchmarks."""

import argparse
import json
import os
import subprocess
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[2]


def summarize(raw):
    runs = raw["samples"]
    result = {}
    keys = ("case", "page", "tick", "effect", "pixels", "reply", "changed")
    for group in zip(*runs, strict=True):
        row = group[0]
        stable = {key: row[key] for key in keys}
        if not all(stable.items() <= entry.items() for entry in group):
            raise ValueError(f"Input or output drift at {row['case']}")
        counts = {key: row[key] for key in ("bands", "invalidated", "submitted", "new_calls", "new_bytes")}
        times = {}
        for key in ("owner_us", "first_us", "last_us", "total_us"):
            values = sorted(r[key] for r in group)
            times[key] = [round(median(values), 2), round(values[(95 * len(values) - 1) // 100], 2)]
        result[row["case"]] = {"result": stable, **counts, **times}
    timed = median(sum(row["total_us"] for row in run) for run in runs)
    return {
        "local": raw["local"],
        "screen": raw["screen"],
        "lines": raw["lines"],
        "runs": len(runs),
        "plain_us": round(median(raw["plain_us"]), 2),
        "traced_us": round(timed, 2),
        "rows": result,
    }


def compare(results, reference):
    if any(results[key] != reference[key] for key in ("screen", "lines", "runs")):
        raise ValueError("Screen, input or repeat count changed")
    for item in reference["rows"]:
        actual = results["rows"].get(item, {}).get("result", {}).copy()
        expected = reference["rows"][item]["result"].copy()
        # A panel-only return deliberately omits the commands member. A
        # second local run must still produce exactly the same reply.
        if results["local"] != reference.get("local", False) and item != "editor":
            actual.pop("reply", None)
            expected.pop("reply", None)
        if actual != expected:
            raise ValueError(f"Changed response or pixels at {item}")
    if list(results["rows"]) != list(reference["rows"]):
        raise ValueError("Changed replay order")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--local", action="store_true", help="Time the device path with no viewer")
    parser.add_argument("--build", type=Path, default=ROOT / "build")
    parser.add_argument("--save", type=Path)
    parser.add_argument("--compare", type=Path)
    args = parser.parse_args()
    file = "puck_trace.exe" if os.name == "nt" else "puck_trace"
    app = args.build / "Release" / file
    if not app.is_file():
        app = args.build / file
    results = summarize(json.loads(subprocess.check_output([app, "--local"] if args.local else [app])))
    if args.compare:
        compare(results, json.loads(args.compare.read_bytes()))
    if args.save:
        args.save.parent.mkdir(parents=True, exist_ok=True)
        args.save.write_text(json.dumps(results, indent=2) + "\n", encoding="ascii")
    print("Host us, median/p95.  Owner   End to end     Changed / submitted   Bands  C++ new calls")
    for case, row in results["rows"].items():
        owner = "/".join(str(round(x)) for x in row["owner_us"])
        total = "/".join(str(round(x)) for x in row["total_us"])
        print(
            f"{case:16} {owner:>11} {total:>12} {row['result']['changed']:>10} / {row['submitted']:<9}"
            f"{row['bands']:>4} {row['new_calls']:>11}"
        )
    print(f"Sequence us  plain {results['plain_us']}  with counters {results['traced_us']}")


if __name__ == "__main__":
    main()
