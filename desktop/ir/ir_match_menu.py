"""Build a dial preview for a local two-key search. This command never downloads data."""

from pathlib import Path

from modules.closet_ir import catalog_cli, ir_match
from third_party.python import openinfrared

from .ir_rows import item, key_item, profile_menu, write_menu


def readings(report):
    rows = []
    if "capture_ids_checked" in report:
        count = report["capture_ids_checked"]
        note = "All distinct" if count == 4 else "Check original presses"
        rows.append(item(f"{count}/4 capture IDs", note))
    for letter, button in zip("AB", report["buttons"], strict=False):
        spread = button["spread_us"]
        drift = f"{spread} us spread" if spread is not None else "Lengths differ"
        count = button["profiles"]
        hits = "1 family" if count == 1 else f"{count} families"
        rows.append(item(f"Button {letter}", f"{drift} / {hits}"))
        for i, (sizes, space) in enumerate(
            zip(button["frame_lengths"], button["longest_space_us"], strict=True), 1
        ):
            frames = "1 frame" if len(sizes) == 1 else f"{len(sizes)} frames"
            rows.append(item(f"{letter}{i}   {sizes[0]} timings", f"{frames} / max gap {space} us"))
    return item("Press details", "Carrier unknown", rows)


def family(db, match):
    path = match["profile"]
    entries = db.entries(path)
    _, brand, model = path.rsplit("/", 2)
    rows = []
    for letter, button in zip("AB", match["buttons"], strict=False):
        # Show all alternate names, even when a profile maps them to one frame.
        keys = [key_item(path, label, entries[label]) for aliases in button["labels"] for label in aliases]
        summary = keys[0]["title"] if len(keys) == 1 else f"{len(keys)} possible labels"
        rows.append(item(f"Button {letter} / {button['error_us']} us", summary, keys))
    remote = profile_menu(path, entries)
    remote["title"] = "Browse family"
    rows.append(remote)
    return item(model, f"{brand} / max {match['worst_us']} us", rows)


def results(db, report, title="Remote matches"):
    matches = report["matches"]
    if report["searched"]:
        note = f"{len(matches)} of {report['searched']} profiles"
        if not matches and all(b["profiles"] for b in report["buttons"]):
            note = "Keys match different families"
        if report.get("best_count", 0) > 1:
            note = f"{report['best_count']} share the best score"
    else:
        note = "Check the search filter" if report["status"] == "No profiles" else "Check both pairs"
    rows = [item(report["status"], note)]
    rows.extend(family(db, match) for match in matches)
    rows.append(readings(report))
    return item(title, "Preview only", rows)


def examples(db):
    """Use the pinned archive to simulate small timing variations, only in memory."""

    def presses(path, key):
        signal = db.entries(path)[key]["signal"]
        return [dict(signal, timings_us=[t + delta for t in signal["timings_us"]]) for delta in (-8, 8)]

    denon = "AV Receiver/Denon/DNK-04-01"
    lg = "TV/LG/NEC-04"
    info = presses(denon, "INFO / OSD")
    cases = [
        ("Denon keys", "AV Receiver/Denon/", info + presses(denon, "RETURN / BACK")),
        ("Shared LG keys", "TV/LG/", presses(lg, "INFO") + presses(lg, "MENU")),
        ("Mixed families", "AV Receiver/Denon/", info + presses("AV Receiver/Denon/DNK-04-07", "CURSOR UP")),
    ]
    return item(
        "Match examples",
        "Simulated presses",
        [
            results(db, ir_match.search(db, signals, contains=folder), title)
            for title, folder, signals in cases
        ],
    )


def main():
    cli = ir_match.parser(archive=openinfrared.CACHE)
    cli.description = __doc__
    cli.add_argument("--output", type=Path, default=Path("build/ir/matches.local.json"))
    args = cli.parse_args()
    if args.output.resolve() in (args.library.resolve(), args.archive.resolve()):
        raise ValueError("Choose a separate file for the generated menu")
    with catalog_cli.pinned(args.archive) as db:
        report = ir_match.run(db, args)
        write_menu(db, results(db, report), args.output)
    print(f"{report['status']} / {len(report['matches'])} of {report['searched']} profiles / {args.output}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as error:
        raise SystemExit(str(error)) from None
