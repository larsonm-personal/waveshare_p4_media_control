"""Measure the real worker slot layouts without booting a diagnostic firmware."""

import argparse
import json
import os
import re
import shlex
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

SLOTS = ("Job", "Response", "Completion", "Observation", "Worker")


def measure(build, header):
    commands = json.loads((build / "compile_commands.json").read_bytes())
    entry = next(row for row in commands if Path(row["file"]).name == "equipment.cpp")
    prefix = entry["command"].rsplit(" -o ", 1)[0]
    source = f'#include "{header.resolve().as_posix()}"\nusing namespace live_room;\n'
    for item in SLOTS:
        source += f'extern "C" {{ char size_{item}[sizeof({item})]; }}\n'
    with TemporaryDirectory(dir=build) as temp:
        relative = Path(temp).name
        obj = f"{relative}/size.o"
        cpp = f"{relative}/sizes.cpp"
        (build / cpp).write_text(source, encoding="utf-8")
        if os.name == "nt":
            # IDF's release include paths alone can exceed CreateProcess's
            # limit. Keep its quoted compiler path and let GCC read the flags.
            compiler, flags = prefix.split(" -", 1)
            response = f"{relative}/flags.rsp"
            (build / response).write_text("-" + flags, encoding="utf-8")
            prefix = f"{compiler} @{response}"
        line = f"{prefix} -o {obj} -c {cpp}"
        subprocess.run(line if os.name == "nt" else shlex.split(line), cwd=build, check=True)
        result = subprocess.run(
            ["riscv32-esp-elf-nm", "-S", obj], cwd=build, check=True, capture_output=True, text=True
        )
        sizes = {name: int(size, 16) for size, name in re.findall(r"\b(\w+) [Bb] size_(\w+)", result.stdout)}
    if sizes.keys() != set(SLOTS):
        raise RuntimeError("Could not read all worker dimensions")
    return sizes


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[2]
    parser = argparse.ArgumentParser()
    parser.add_argument("--build", type=Path, default=root / "hardware/build-live")
    parser.add_argument("--source", type=Path, default=root)
    args = parser.parse_args()
    print(json.dumps(measure(args.build, args.source / "hardware/main/room/equipment.h"), sort_keys=True))
