"""Summarize or compare private single-boot panel trials offline."""

import argparse
import re
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

HEADER = "mode rows ppa reporting"
CORES = ("cpu0", "cpu1")
# esp_lvgl_adapter 0.7.3 tear modes paired with hardware/main/CMakeLists.txt.
LAYOUTS = {(4, 50): "50", (4, 96): "96", (4, 128): "128", (3, 466): "direct", (1, 466): "full"}
FIELDS = {
    "GFX": (
        "us frames bands px refresh max flush wait dma fill blend errors internal "
        "psram over60 over30 median p95 free psfree locks lock_wait lock_held max_wait max_held cpu0 cpu1 "
        "manager0 manager1 draw0 draw1"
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
        elif name in CORES:
            busy, _, duration = raw.partition("/")
            values[name] = number(busy)
            values[name + "_us"] = number(duration)
            if values[name] > values[name + "_us"]:
                raise ValueError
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
        if values["manager0"] + values["manager1"] > values["frames"]:
            raise ValueError
        if not values["over30"] <= values["over60"] <= values["frames"] <= values["bands"]:
            raise ValueError
        if values["internal"] > values["free"] or values["psram"] > values["psfree"]:
            raise ValueError
    return values


def number(raw):
    if not re.fullmatch(r"[0-9]{1,20}", raw):
        raise ValueError
    return int(raw)


def load_percentages(values, missing):
    parts = []
    for key in CORES:
        percent = "-" if key in missing else f"{100 * values[key] / values[key + '_us']:.1f}%"
        parts.append(f"{key}={percent}")
    return "   ".join(parts)


def placement(values):
    other = values["frames"] - values["manager0"] - values["manager1"]
    return (
        f"Core 0/1   lvgl={values['manager0']}/{values['manager1']}   "
        f"other refreshes={other}   swdraw={values['draw0']}/{values['draw1']}"
    )


@dataclass
class Trial:
    layout: str
    ppa: bool
    totals: dict[str, Counter]
    minima: dict[str, int]
    maxima: Counter
    report: str
    problems: list[str]

    @property
    def variant(self):
        return self.layout + ("-ppa" if self.ppa else "")


def read_trial(lines):
    totals = {name: Counter() for name in FIELDS}
    minima = {}
    maxima = Counter()
    layout = None
    ppa = False
    result = []
    problems = []
    incomplete = set()
    for index, line in enumerate(lines, start=1):
        match = re.search(r"\bPUCK-(GFX|INPUT|PRESS)\b(.*)", line)
        if not match:
            continue
        kind, body = match.groups()
        try:
            row = fields(kind, body.strip())
        except ValueError:
            raise ValueError(f"Malformed {kind} counters on line {index}") from None
        if "reporting" in row:
            layout = LAYOUTS.get((row["mode"], row["rows"]))
            if result or not layout or row["reporting"] != 1 or row["ppa"] > 1:
                raise ValueError("Use one boot with a supported display mode and reporting=1")
            ppa = bool(row["ppa"])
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
        label = f"{kind} window {total['windows']}"
        details = []
        if kind == "GFX":
            missing = [core for core in CORES if not row[core + "_us"]]
            incomplete.update(missing)
            problems.extend(f"{label} missing {core} sample" for core in missing)
            details.append(load_percentages(row, missing))
            details.append(placement(row))
        if "median" in row:
            count = row.get("frames", row.get("paired"))
            if count:
                if row["median"] is None:
                    problems.append(f"{label} exceeded the sample limit")
                else:
                    maxima[kind] = max(maxima[kind], row["p95"])
                    details.append(
                        f"n={count}   median={row['median']}   p95={row['p95']}   max={row['max']} us"
                    )
        if details:
            result.append("   ".join([label, *details]))

    gfx, press, edges = (totals[kind] for kind in ("GFX", "PRESS", "INPUT"))
    if not (gfx or press or edges):
        raise ValueError("No panel samples")
    if gfx:
        result.append("Non-idle across graphics windows   " + load_percentages(gfx, incomplete))
        result.append(placement(gfx))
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
    if edges:
        result.extend(
            f"{key}={edges[key]}   close={edges[key + '_close']}   min_us={minima.get(key + '_min_us', '-')}"
            for key in ("cw", "ccw", "pwr")
        )
        if edges["dropped"]:
            problems.append(f"{edges['dropped']} dropped input samples")
    result.extend("CHECK   " + problem for problem in problems)
    return Trial(layout, ppa, totals, minima, maxima, "\n".join(result), problems)


def summarize(lines):
    trial = read_trial(lines)
    if trial.totals["PRESS"]["skipped"]:
        return trial.report + "\nCHECK   Unpaired presses excluded from timings", True
    return trial.report, bool(trial.problems)


def metrics(trial, include_presses):
    gfx = trial.totals["GFX"]
    n = gfx["frames"]
    yield "Active windows", gfx["windows"]
    yield "Active seconds", gfx["us"] / 1_000_000
    yield "Refreshes", n
    yield "Refreshes/s", 1_000_000 * n / gfx["us"]
    yield "Mean refresh us", gfx["refresh"] / n
    yield "Highest window p95 us", trial.maxima["GFX"]
    yield "Over 16,666 us (%)", 100 * gfx["over60"] / n
    yield "Over 33,333 us (%)", 100 * gfx["over30"] / n
    for key in ("bands", "px", "flush", "wait"):
        unit = " us" if key in ("flush", "wait") else ""
        yield f"{key}{unit}/refresh", gfx[key] / n
    for key in ("dma", "fill", "blend"):
        yield f"{key} calls/refresh", gfx[key] / n
        yield f"{key} pixels/refresh", gfx[key + "_px"] / n
    for core in CORES:
        yield f"{core} non-idle (%)", 100 * gfx[core] / gfx[core + "_us"]
    for core in (0, 1):
        yield f"lvgl core {core} (% of refreshes)", 100 * gfx[f"manager{core}"] / n
        yield f"swdraw core {core} tasks/refresh", gfx[f"draw{core}"] / n
    for pool, free, largest in (("Internal", "free", "internal"), ("PSRAM", "psfree", "psram")):
        yield f"{pool} min free bytes", trial.minima[free]
        yield f"{pool} min largest block", trial.minima[largest]
    press = trial.totals["PRESS"]
    if include_presses and press["paired"]:
        yield "Paired presses", press["paired"]
        yield "Mean press us", (press["queue"] + press["prepare"] + press["refresh"]) / press["paired"]
        yield "Highest press window p95 us", trial.maxima["PRESS"]


def compare(reference, candidate):
    a, b = read_trial(reference), read_trial(candidate)
    if a.layout != b.layout and a.ppa != b.ppa:
        raise ValueError("Change the buffer layout or PPA separately")
    problems = []
    for label, trial in (("Reference", a), ("Candidate", b)):
        problems.extend(f"{label}   {issue}" for issue in trial.problems)
        if not trial.totals["GFX"]["frames"]:
            problems.append(f"{label} has no refreshes")
    if a.totals["PRESS"]["down"] != b.totals["PRESS"]["down"]:
        problems.append("Different press counts")
    if any(a.totals["INPUT"][key] != b.totals["INPUT"][key] for key in ("cw", "ccw", "pwr")):
        problems.append("Different input edge counts")
    if problems:
        return "\n".join("CHECK   " + problem for problem in problems), True

    change = "repeat" if a.variant == b.variant else "layout" if a.layout != b.layout else "PPA"
    lines = [
        f"Reference {a.variant}   Candidate {b.variant}   Change {change}",
        f"{'Metric':30} {'Reference':>14} {'Candidate':>14} {'Delta':>14}",
    ]
    # Motion can cancel a stationary press without invalidating the refreshes.
    skipped = any(trial.totals["PRESS"]["skipped"] for trial in (a, b))
    right = dict(metrics(b, not skipped))
    for name, before in metrics(a, not skipped):
        after = right[name]
        digits = 0 if isinstance(before, int) else 3
        lines.append(f"{name:30} {before:14.{digits}f} {after:14.{digits}f} {after - before:+14.{digits}f}")
    for label, trial in (("Reference", a), ("Candidate", b)):
        gfx = trial.totals["GFX"]
        if trial.ppa and not (gfx["fill"] or gfx["blend"]):
            lines.append(f"{label} requested PPA but recorded no successful fills or blends")
    if skipped:
        lines.append("CHECK   Unpaired presses. Review motion and repeat stationary taps separately")
    return "\n".join(lines), skipped


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--compare", type=Path, metavar="CANDIDATE", help="compare a matched graphics run")
    args = parser.parse_args()
    try:
        with args.log.open(encoding="utf-8", errors="replace") as stream:
            if args.compare:
                with args.compare.open(encoding="utf-8", errors="replace") as candidate:
                    report, check = compare(stream, candidate)
            else:
                report, check = summarize(stream)
    except OSError:
        parser.error("Cannot read the selected trial")
    except ValueError as error:
        parser.error(str(error))
    print(report)
    return int(check)


if __name__ == "__main__":
    raise SystemExit(main())
