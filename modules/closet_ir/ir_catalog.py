"""Read an already verified OpenInfrared archive supplied by the caller."""

import json
from dataclasses import dataclass
from zipfile import ZipFile

from . import pronto
from .waveform import checked_signal


@dataclass(frozen=True)
class Catalog:
    """The owner keeps the ZIP open for the duration of the search."""

    archive: ZipFile
    revision: str

    @property
    def root(self):
        return f"database-{self.revision}/"

    def profiles(self):
        root = self.root
        return sorted(
            (
                name[len(root) : -5]
                for name in self.archive.namelist()
                if name.startswith(root) and name.endswith(".json")
            ),
            key=str.casefold,
        )

    def entries(self, profile):
        try:
            data = self.archive.read(self.root + profile + ".json")
        except KeyError:
            raise ValueError(f"Unknown profile: {profile}") from None
        return inspect(json.loads(data))

    def license_bytes(self):
        return self.archive.read(self.root + "LICENSE.txt")


def inspect(buttons):
    """Group identical output frames even when upstream gives them different labels."""
    entries = {}
    aliases = {}
    for name, code in buttons.items():
        try:
            signal = checked_signal(pronto.decode(code))
        except ValueError as error:
            entries[name] = {"error": str(error)}
            continue
        identity = signal["carrier_hz"], tuple(signal["timings_us"])
        labels = aliases.setdefault(identity, [])
        labels.append(name)
        entries[name] = {"signal": signal, "labels": labels}
    return entries


def caution(profile, entry):
    if "error" in entry:
        return entry["error"]
    if profile.startswith("AV Receiver/Denon/DNK-") and len(entry["signal"]["timings_us"]) == 91:
        return "Check 44-bit frame"
    if len(entry["labels"]) > 1:
        return "Check aliases"
    return "Unverified"


def preview(profile, button, entry):
    status = caution(profile, entry)
    result = {"profile": profile, "button": button, "status": status}
    if "signal" in entry:
        signal = entry["signal"]
        result.update(
            aliases=[name for name in entry["labels"] if name != button],
            carrier_hz=signal["carrier_hz"],
            timing_count=len(signal["timings_us"]),
            duration_us=sum(map(abs, signal["timings_us"])),
        )
    return result
