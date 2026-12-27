"""Build a fictional IR pack without using household files or a transmitter."""

import json
import sys
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory

from modules.closet_ir import ir_library, ir_pack, ir_trial


def record(db, library, name, outcome="worked", mode="Sample mode"):
    plan = ir_trial.prepare(
        db,
        name,
        library,
        target="Test player",
        mode=mode,
        expect="Demo effect",
        check="Check display",
        node="private-node",
    )
    # Synthetic journal transitions only. No connection or transmission.
    ir_trial.transition(db, plan["id"], "prepared", "attempted")
    if outcome != "attempted":
        ir_trial.transition(db, plan["id"], "attempted", outcome, "Private test note")
    return plan["id"]


def populate(folder):
    library = folder / "commands.local.json"
    journal = folder / "trials.local.sqlite3"
    example = {
        "database": "Example",
        "revision": "abc123",
        "license": "Test only",
        "profile": 'Player/"D\xe9monstration"',
        "button": "INFO",
        "status": "Check aliases",
        "aliases": ["DISPLAY", "Info\\Menu"],
    }
    with closing(ir_trial.journal(journal)) as db:
        for index, (name, length) in enumerate(
            (("disc.info", 67), ("disc.back", 99), ("disc.menu", 67), ("other.unused", 3))
        ):
            timings = [8000 + index, -70000] + [500, -600] * ((length - 3) // 2) + [510]
            signal = {"carrier_hz": 38000 + index * 1000, "timings_us": timings}
            ir_library.save_signal(name, signal, library, origin=example if index == 0 else None)
            record(db, library, name)
    return library, journal


if __name__ == "__main__":
    with TemporaryDirectory() as folder:
        library, journal = populate(Path(folder))
        layout = Path(folder) / "config.local.json"
        home = {
            "left": {"label": "Back", "ir": ir_library.lookup("disc.back", library)},
            "top": {"label": "Menu", "ir": ir_library.lookup("disc.menu", library)},
            "bottom": "scenes",
        }
        layout.write_text(json.dumps({"pages": {"home": home}}), encoding="utf-8")
        ir_pack.main(
            [
                "1",
                "2",
                "3",
                "--library",
                str(library),
                "--journal",
                str(journal),
                "--layout",
                str(layout),
                "--write",
                sys.argv[1],
            ]
        )
