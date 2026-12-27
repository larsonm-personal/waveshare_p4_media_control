"""Move completed backlog items to docs/done.md and refresh both summaries."""

import argparse
import re
from pathlib import Path

DOCS = Path(__file__).resolve().parents[1] / "docs"
# A task owns its indented notes and checklists, including intervening blank lines.
ITEM = re.compile(r"^- \[([ xX])\] \*\*([^*\n]+)\*\* .*\n(?:(?:  .*)?\n)*", re.MULTILINE)
SUMMARY = re.compile(r"^\*\*\d+ open \| \d+ done \| \d+ total\*\*$", re.MULTILINE)


def sections(text):
    result = {}
    for section in re.split(r"(?m)(?=^##+ )", text):
        title = section.partition("\n")[0]
        if title in result:
            raise ValueError(f"Repeated heading: {title}")
        result[title] = section
    return result


def organize(backlog, done):
    active = sections(backlog.rstrip() + "\n")
    archive = sections(done)
    for title, section in active.items():
        for item in ITEM.finditer(section):
            if item[1] == " ":
                continue
            if re.search(r"^ +- \[ \] ", item[0], re.MULTILINE):
                raise ValueError(f"{item[2]} still has open steps")
            block = item[0].rstrip()
            archive[title] = archive.get(title, title).rstrip() + "\n\n" + block + "\n\n"
            active[title] = active[title].replace(item[0], "", 1)

    backlog = "".join(active.values()).rstrip() + "\n"
    done = "".join(archive.values()).rstrip() + "\n"
    ids = set()
    pending = 0
    for document, checked in ((backlog, " "), (done, "x")):
        items = list(ITEM.finditer(document))
        if len(items) != len(re.findall(r"^- \[[ xX]\]", document, re.MULTILINE)):
            raise ValueError("Use '- [ ] **ID** Title' for each top-level item")
        for item in items:
            if item[2] in ids:
                raise ValueError(f"Duplicate backlog ID: {item[2]}")
            if item[1].lower() != checked:
                raise ValueError(f"Check the status of {item[2]}")
            ids.add(item[2])
            if checked == " ":
                pending += 1
    counts = f"{pending} open | {len(ids) - pending} done | {len(ids)} total"
    if not SUMMARY.search(backlog) or not SUMMARY.search(done):
        raise ValueError("Missing item counts in backlog.md or done.md")
    summary = f"**{counts}**"
    return SUMMARY.sub(summary, backlog), SUMMARY.sub(summary, done), counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Report pending updates without writing files")
    args = parser.parse_args()
    backlog = DOCS / "backlog.md"
    done = DOCS / "done.md"
    before = backlog.read_text(encoding="ascii")
    history = done.read_text(encoding="ascii")
    try:
        updated, archived, counts = organize(before, history)
    except ValueError as error:
        raise SystemExit(str(error)) from error
    print(counts)
    if args.check and (before, history) != (updated, archived):
        raise SystemExit("Run python tools/backlog.py to update the backlog and archive.")
    if history != archived:
        done.write_text(archived, encoding="ascii", newline="\n")
    if before != updated:
        backlog.write_text(updated, encoding="ascii", newline="\n")


if __name__ == "__main__":
    main()
