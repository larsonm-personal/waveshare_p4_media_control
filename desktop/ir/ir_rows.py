"""Shared preview rows for the desktop IR menus."""

import json
import textwrap
from collections import defaultdict

from modules.closet_ir import ir_catalog as catalog
from modules.closet_ir.ir_library import replace_file

from .ir_functions import GROUPS, group_for, words


def write_menu(db, page, path):
    """Keep the source notice and format identical for searches and the room menu."""
    menu = {
        "version": 1,
        "source": "OpenInfrared",
        "revision": db.revision,
        "license": "GPL-2.0",
        **page,
    }
    write_page(menu, path, notice=db.license_bytes())


def check_destination(path, source, title):
    """A private library, trial preview and settings can all end in .local.json."""
    if not path.exists() and not path.is_symlink():
        return
    error = "Choose a separate output file for this IR preview"
    if path.is_symlink() or not path.is_file():
        raise ValueError(error)
    try:
        old = json.loads(path.read_text(encoding="utf-8"))
    except ValueError as exc:
        raise ValueError(error) from exc
    allowed = {"version", "source", "revision", "license", "title", "note", "items"}
    if (
        not isinstance(old, dict)
        or old.keys() - allowed
        or old.get("version") != 1
        or old.get("source") != source
        or old.get("title") != title
        or not isinstance(old.get("items"), list)
    ):
        raise ValueError(error)


def check_notice(path, notice):
    license_path = path.with_name("OpenInfrared-LICENSE.txt")
    if license_path.resolve() == path.resolve() or license_path.is_symlink():
        raise ValueError("Choose a separate file for the preview and catalog notice")
    if license_path.exists() and (not license_path.is_file() or license_path.read_bytes() != notice):
        raise ValueError("Choose a separate folder for the catalog notice")
    return license_path


def write_page(menu, path, *, notice=None):
    check_destination(path, menu["source"], menu["title"])
    data = (json.dumps(menu, ensure_ascii=False) + "\n").encode("utf-8")
    path.parent.mkdir(parents=True, exist_ok=True)
    if notice is not None:
        license_path = check_notice(path, notice)
        if not license_path.exists():
            replace_file(license_path, notice)
    replace_file(path, data)


def item(title, note="", children=()):
    result = {"title": title, "note": note}
    if children:
        result["items"] = children
    return result


def field(label, text):
    lines = textwrap.wrap(text, width=22)
    detail = [item(line) for line in lines] if len(lines) > 1 else []
    return item(label, text, detail)


def key_item(profile, key, entry, matches=()):
    model = profile.split("/")[-1]
    summary = catalog.preview(profile, key, entry)
    hz, count = summary["carrier_hz"], summary["timing_count"]
    rows = [
        item(part, model if i == 0 else "Key continued")
        for i, part in enumerate(textwrap.wrap(key, width=22) or ["(unnamed)"])
    ]
    status = summary["status"]
    if len(matches) > 1 and status == "Unverified":
        status = "Check aliases"
    aliases = summary["aliases"] + [alias for other, alias in matches if other != profile]
    if any(alias != key and "POWER TOGGLE" in words(alias) for alias in aliases):
        status = "Power toggle alias"
    rows.extend(
        [
            item(status, "Candidate only"),
            item(f"{hz} Hz", f"{count} timings / {summary['duration_us'] / 1000:.1f} ms"),
        ]
    )
    rows.extend(item(alias or "(unnamed)", "Same waveform") for alias in summary["aliases"])
    for other, alias in matches:
        if other != profile:
            rows.append(item(alias or "(unnamed)", "Same / " + other.split("/")[-1]))
    rows.extend(item(part, "Catalog profile") for part in textwrap.wrap(profile, width=22))
    note = model if matches and status != "Power toggle alias" else status
    button = item(key or "(unnamed)", note, rows)
    button["profile"] = profile
    button["button"] = key
    return button


def profile_menu(profile, entries):
    groups = defaultdict(list)
    model = profile.split("/")[-1]
    for key, entry in entries.items():
        if "signal" in entry:
            groups[group_for(key)].append(key_item(profile, key, entry))
    if not groups:
        return None
    children = [
        item(label, f"{len(groups[label])} keys", groups[label]) for label in GROUPS if label in groups
    ]
    count = sum(map(len, groups.values()))
    note = f"Remote / {count} of {len(entries)} keys"
    if model.startswith("DNK-"):
        note = f"Check frame / {count} of {len(entries)} keys"
    return item(model, note, children)
