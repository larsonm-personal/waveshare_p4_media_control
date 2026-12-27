"""Build a private, read-only review of saved imports for the simulator."""

from pathlib import Path

from modules.closet_ir import catalog_cli, ir_review
from modules.closet_ir import ir_catalog as catalog
from third_party.python import openinfrared

from .ir_rows import field, item, write_menu


def button(row, revision):
    details = []
    if row.get("changes"):
        details.append(item("Signal changed", " and ".join(row["changes"])))
    if row.get("reason"):
        details.append(field("Cannot compare", row["reason"]))
    for key, label in (
        ("added_aliases", "New alias"),
        ("removed_aliases", "Alias removed"),
        ("old_signal_labels", "Old signal now"),
    ):
        details.extend(field(label, name) for name in row.get(key, []))
    if row.get("changes") == []:
        details.append(item("Same signal", "Carrier and timings"))
    details += [
        field("Local button", row["name"]),
        field("Catalog key", row["button"]),
        field("Profile", row["profile"]),
    ]
    for source in ("saved", "current"):
        warning = row.get(source + "_status")
        if warning:
            details.append(field(source.capitalize() + " warning", warning))
        if source + "_hz" in row:
            hz, count = row[source + "_hz"], row[source + "_count"]
            details.append(item(source.capitalize() + " signal", f"{hz} Hz / {count} timings"))
    details.extend(
        field("Saved alias", name)
        for name in row["saved_aliases"]
        if name not in row.get("removed_aliases", [])
    )
    details += [field("Saved revision", row["saved_revision"]), field("New revision", revision)]
    return item(row["name"], row["state"], details)


def examples():
    """A fictional catalog update. Building the public menu never opens a library."""

    def pulse(mark):
        return f"0000 006D 0002 0000 {mark:04X} 0020 0010 0B19"

    before = catalog.inspect(
        {"POWER ON": pulse(16), "MENU": pulse(17), "INFO": pulse(18), "INPUT": pulse(19)}
    )
    after = catalog.inspect(
        {
            "POWER ON": pulse(16),
            "POWER TOGGLE": pulse(16),
            "MENU": pulse(20),
            "DISPLAY": pulse(18),
            "INPUT": pulse(19),
        }
    )
    rows = []
    for key, entry in before.items():
        name = key.split()[0].lower()
        origin = {"profile": "TV/Example/R1", "button": key, "status": "Unverified", "revision": "Example A"}
        saved = dict(entry["signal"], origin=origin)
        rows.append(button(ir_review.compare("demo." + name, saved, after), "Example B"))
    return item("Update examples", "Simulated revisions", rows)


def generate(archive, library, directory):
    output = directory / "review.local.json"
    inputs = {archive.resolve(), library.resolve()}
    if inputs.intersection({output.resolve(), (directory / "OpenInfrared-LICENSE.txt").resolve()}):
        raise ValueError("Use a separate folder for the preview")
    with catalog_cli.pinned(archive) as db:
        report = ir_review.review(db, library)
        rows = [button(row, report["revision"]) for row in report["buttons"]]
        if not rows:
            rows.append(item("No imports", "No OpenInfrared keys"))
        if report["skipped"]:
            rows.append(item("Other sources", f"{report['skipped']} skipped"))
        write_menu(db, item("IR review", "Read only", rows), output)
    return output


if __name__ == "__main__":
    parser = ir_review.parser(archive=openinfrared.CACHE)
    parser.description = __doc__
    parser.add_argument("--directory", type=Path, default=Path("build/ir"))
    args = parser.parse_args()
    try:
        print(generate(args.archive, args.library, args.directory))
    except (ValueError, OSError) as error:
        raise SystemExit(str(error)) from None
