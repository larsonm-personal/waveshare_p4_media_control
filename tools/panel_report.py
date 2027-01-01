"""Summarize a private, single-boot panel trial. No device or network access."""

import argparse
import re
from collections import Counter
from pathlib import Path

HEADER = "mode rows ppa reporting"
FIELDS = {
    "GFX": (
        "us frames bands px refresh max flush wait dma fill blend errors internal "
        "psram over60 over30 median p95 free psfree locks lock_wait lock_held max_wait max_held"
    ),
    "PRESS": "us down paired skipped queue prepare refresh max median p95",
    "INPUT": "us cw cw_close cw_min_us ccw ccw_close ccw_min_us pwr pwr_close pwr_min_us dropped",
}


def fields(kind, body):
    """Accept only diagnostic counters. Never echo an untrusted serial line."""
    names = HEADER if kind == "GFX" and body.startswith("mode=") else FIELDS[kind]
    pairs = body.split()
    if len(pairs) != len(names.split()):
        raise ValueError
    values = {}
    for expected, item in zip(names.split(), pairs, strict=True):
        name, _, raw = item.partition("=")
        if name != expected:
            raise ValueError
        if name in ("dma", "fill", "blend"):
            calls, _, pixels = raw.partition("/")
            values[name] = number(calls)
            values[name + "_px"] = number(pixels)
        elif raw == "-" and (name in ("median", "p95") or name.endswith("_min_us")):
            values[name] = None
        else:
            values[name] = number(raw)
    if not values.get("us", 1):
        raise ValueError
    if "median" in values:
        n = values["frames" if kind == "GFX" else "paired"]
        limit = 512 if kind == "GFX" else 32
        if 0 < n <= limit:
            if (
                None in (values["median"], values["p95"])
                or not values["median"] <= values["p95"] <= values["max"]
            ):
                raise ValueError
        elif (values["median"], values["p95"]) != (None, None):
            raise ValueError
    if "frames" in values:
        if not values["over30"] <= values["over60"] <= values["frames"] <= values["bands"]:
            raise ValueError
        if values["internal"] > values["free"] or values["psram"] > values["psfree"]:
            raise ValueError
    return values


def number(raw):
    if not re.fullmatch(r"[0-9]{1,20}", raw):
        raise ValueError
    return int(raw)


def summarize(lines):
    totals = {name: Counter() for name in FIELDS}
    minima = {}
    maxima = Counter()
    result = []
    problems = []
    for index, line in enumerate(lines, start=1):
        match = re.search(r"\bPUCK-(GFX|INPUT|PRESS) (.*)", line)
        if not match:
            continue
        kind, body = match.groups()
        try:
            row = fields(kind, body)
        except ValueError:
            raise ValueError(f"Malformed {kind} counters on line {index}") from None
        if "reporting" in row:
            if result or row["reporting"] != 1 or row["ppa"] > 1 or row["rows"] not in (50, 96, 128, 466):
                raise ValueError("Use one boot with a valid reporting=1 header")
            result.append("Mode {mode}, {rows} rows, PPA {ppa}".format(**row))
            continue
        if not result:
            raise ValueError("Missing PUCK-GFX startup line")
        total = totals[kind]
        total.update(
            {
                name: value
                for name, value in row.items()
                if value is not None and name not in ("median", "p95", "max")
            }
        )
        total["windows"] += 1
        for name in ("internal", "psram", "free", "psfree", "cw_min_us", "ccw_min_us", "pwr_min_us"):
            if row.get(name) is not None:
                minima[name] = min(minima.get(name, row[name]), row[name])
        for name in ("max_wait", "max_held"):
            maxima[name] = max(maxima[name], row.get(name, 0))
        if "median" in row:
            count = row.get("frames", row.get("paired"))
            if count:
                label = f"{kind} window {total['windows']}"
                if row["median"] is None:
                    problems.append(f"{label} exceeded the sample limit")
                else:
                    result.append(
                        f"{label}   n={count}   median={row['median']}   "
                        f"p95={row['p95']}   max={row['max']} us"
                    )

    gfx, press, edges = (totals[kind] for kind in ("GFX", "PRESS", "INPUT"))
    if not (gfx or press or edges):
        raise ValueError("No panel samples")
    if gfx:
        n = gfx["frames"]
        if n:
            rate = 1_000_000 * n / gfx["us"]
            result.append(
                f"{n} refreshes over {gfx['windows']} active windows   {rate:.2f}/s   "
                f"mean={gfx['refresh'] / n:.1f} us   over60={gfx['over60']}   over30={gfx['over30']}"
            )
        result.append("Bands {bands}   px={px}   flush={flush}   wait={wait} us".format_map(gfx))
        result.append("   ".join(f"{k}={gfx[k]}/{gfx[k + '_px']}" for k in ("dma", "fill", "blend")))
        result.append(
            f"Locks {gfx['locks']}   wait={gfx['lock_wait']}   held={gfx['lock_held']}   "
            f"max wait={maxima['max_wait']}   max held={maxima['max_held']} us"
        )
        result.append(
            "Min free/largest bytes   internal={free}/{internal}   PSRAM={psfree}/{psram}".format_map(minima)
        )
        if gfx["errors"]:
            problems.append(f"{gfx['errors']} rejected driver calls")
    if press:
        n = press["paired"]
        result.append("Presses {down}   paired={paired}   skipped={skipped}".format_map(press))
        if n:
            result.append(
                "Mean us   " + "   ".join(f"{k}={press[k] / n:.1f}" for k in ("queue", "prepare", "refresh"))
            )
        if press["down"] != n + press["skipped"]:
            problems.append("Press counts cross the capture boundary")
        if press["skipped"]:
            problems.append("Unpaired presses excluded from timings")
    if edges:
        result.extend(
            f"{key}={edges[key]}   close={edges[key + '_close']}   min_us={minima.get(key + '_min_us', '-')}"
            for key in ("cw", "ccw", "pwr")
        )
        if edges["dropped"]:
            problems.append(f"{edges['dropped']} dropped input samples")
    result.extend("CHECK   " + problem for problem in problems)
    return "\n".join(result), bool(problems)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    try:
        with args.log.open(encoding="utf-8", errors="replace") as stream:
            report, check = summarize(stream)
    except OSError:
        parser.error("Cannot read the selected trial")
    except ValueError as error:
        parser.error(str(error))
    print(report)
    return int(check)


if __name__ == "__main__":
    raise SystemExit(main())
