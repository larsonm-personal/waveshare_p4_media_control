"""Prepare the four room shortcuts as temporary Beamhound input files."""

import argparse
from pathlib import Path

from modules.closet_ir import catalog_cli
from third_party.python import openinfrared

from .build_ir_menu import ROOM, room_profiles

# Beamhound reads category/brand/model.ir. Use its native category names.
FOLDERS = {
    "AV Receiver": "Audio_and_Video_Receivers",
    "DVD": "DVD_Players",
    "TV": "TVs",
    "Cable Box": "Cable_Boxes",
}


def build(db, output):
    profiles = db.profiles()
    count = 0
    for role, folder, first in ROOM:
        kind, brand = folder.split("/")
        destination = output / FOLDERS[kind] / brand
        destination.mkdir(parents=True, exist_ok=True)
        for profile in room_profiles(profiles, role, folder, first):
            model = profile.split("/")[-1]
            lines = [
                "Filetype: IR signals file",
                "Version: 1",
                f"# OpenInfrared {db.revision} {profile}",
            ]
            for label, entry in db.entries(profile).items():
                if "signal" not in entry:
                    continue
                signal = entry["signal"]
                pulses = " ".join(str(abs(t)) for t in signal["timings_us"])
                lines.extend(
                    (
                        "#",
                        f"name: {label}",
                        "type: raw",
                        f"frequency: {signal['carrier_hz']}",
                        f"data: {pulses}",
                    )
                )
            if len(lines) > 3:
                (destination / (model + ".ir")).write_text("\n".join(lines) + "\n", encoding="utf-8")
                count += 1
    (output / "OpenInfrared-LICENSE.txt").write_bytes(db.license_bytes())
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, help="Use the verified local OpenInfrared ZIP")
    parser.add_argument("--output", type=Path, default=Path("build/ir/picker"))
    args = parser.parse_args()
    if not args.archive:
        openinfrared.fetch()
    with catalog_cli.pinned(args.archive) as db:
        count = build(db, args.output)
    print(f"Prepared {count} room profiles for Beamhound in {args.output}")


if __name__ == "__main__":
    main()
