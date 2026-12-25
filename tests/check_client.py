"""Run with each optional client's actual CTest interpreter."""
from importlib.metadata import PackageNotFoundError, version
from pathlib import Path
import sys


module = Path(sys.argv[1])
for line in (module / "requirements.txt").read_text(encoding="utf-8").splitlines():
    pin = line.partition("#")[0].strip()
    if not pin:
        continue
    package, expected = pin.split("==")
    try:
        actual = version(package)
    except PackageNotFoundError:
        sys.exit(f"{module.name} requires {pin}, which is missing.")
    if actual != expected:
        sys.exit(f"{module.name} requires {pin}, found {actual}.")
    print(f"{module.name} uses {pin}")

if module.name == "closet_ir":
    # The lightweight IR suite skips two checks if these models are missing.
    from aioesphomeapi.model import InfraredCapability, InfraredInfo, RadioFrequencyInfo
