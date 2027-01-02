"""Compare the Rust picker inputs against the pinned offline timing matcher."""

import argparse
import json
import subprocess
from pathlib import Path

from modules.closet_ir import ir_match
from modules.closet_ir.catalog_cli import pinned
from tools.ir_raw_index import DENON, LG, PANASONIC


def presses(db, name, key):
    raw = db.entries(name)[key]["signal"]["timings_us"]
    return [{"timings_us": [t + shift for t in raw], "carrier_hz": 45000} for shift in (-8, 8)]


def cases(db):
    a = presses(db, DENON, "INFO / OSD")
    b = presses(db, DENON, "RETURN / BACK")
    yield "full", a + b, {}
    yield "brand", a + b, {"contains": "denon/", "tolerance_us": 24}
    yield "aliases", presses(db, LG, "INFO") + presses(db, LG, "MENU"), {"contains": "tv/lg/"}
    yield "unknown", a + b, {"contains": "NoSuchBrand/"}
    yield (
        "mixed",
        a + presses(db, "AV Receiver/Denon/DNK-04-07", "CURSOR UP"),
        {"contains": "AV Receiver/Denon/"},
    )
    pan = presses(db, PANASONIC, "PLAY") + presses(db, PANASONIC, "STOP")
    pan[0]["timings_us"] += [-40000] + pan[0]["timings_us"]
    yield "length", pan, {}
    yield "gap", pan, {"contains": "DVD/Panasonic/", "gap_us": 40000}
    yield "same", a + a, {}
    yield "noise", a + b, {"tolerance_us": 2}


def expected(report):
    errors = {
        "Repeat lengths differ": "LengthsDiffer",
        "Keys too similar": "KeysTooSimilar",
        "Repeats disagree": "RepeatsDisagree",
    }
    if report["status"] in errors:
        return {"error": errors[report["status"]]}
    return {
        "searched": report["searched"],
        "profiles": [button["profiles"] for button in report["buttons"]],
        "spread_us": [button["spread_us"] for button in report["buttons"]],
        "best_count": report.get("best_count", 0),
        "matches": report["matches"],
    }


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("driver", type=Path)
    cli.add_argument("index", type=Path, help="Full local index.bin")
    cli.add_argument("--archive", type=Path)
    args = cli.parse_args()
    with pinned(args.archive) as db:
        for name, signals, options in cases(db):
            request = dict(options, frames=[s["timings_us"] for s in signals])
            output = subprocess.run(
                [args.driver, args.index], input=json.dumps(request).encode(), capture_output=True, check=True
            )
            actual = json.loads(output.stdout)
            us = actual.pop("us", None)
            report = ir_match.search(db, signals, **options)
            if actual != expected(report):
                raise ValueError(f"Rust disagrees on {name}: {actual} versus {expected(report)}")
            print(name, report["status"], len(report["matches"]), "candidates", us, "us", flush=True)


if __name__ == "__main__":
    main()
