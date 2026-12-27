"""One bounded observation of the regular Denon watch. No network or disk access."""

import json
import math
import time


def heos_fields(data):
    # Keep only the facts used by the comparison, including zero positions.
    if not isinstance(data, dict):
        raise ValueError("Invalid HEOS report")
    state = data.get("state")
    if state in ("LIMIT", "NO_MATCH", "UNAVAILABLE"):
        return {"state": state}
    if state not in ("PLAYING", "PAUSED", "STOPPED", "UNKNOWN"):
        raise ValueError("Invalid HEOS state")
    fields = ("media_revision", "source_id", "position_ms", "duration_ms")
    return {"state": state, **{k: data[k] for k in fields if type(data.get(k)) is int}}


class DenonRecording:
    WAIT_SECONDS = 600
    RECORD_SECONDS = 60
    MAX_CHANGES = 256

    def __init__(self, owner, heos_host=None):
        self.owner = owner
        self.heos_host = heos_host
        self.last_change = None
        self.change_count = 0
        self.samples = []
        self.origin = None
        self.deadline = time.monotonic() + self.WAIT_SECONDS
        self.finished = False

    def observe(self, started, sample):
        # Use the start of the first active poll as time zero. Ignore retained
        # standby settings and errors until the main zone is known to be on.
        if self.finished or sample.received >= self.deadline:
            self.finished = True
            return
        reading = sample.value
        if self.origin is None:
            if reading.get("on") is not True:
                return
            self.origin = started
            self.deadline = started + self.RECORD_SECONDS

        self.samples.append(
            {
                "start_ms": round((started - self.origin) * 1000),
                "at_ms": round((sample.received - self.origin) * 1000),
                "denon": reading if "on" in reading else {},
            }
        )
        if self.heos_host:
            # Each interval begins at the completed poll. Events retain their
            # own timestamps and do not contribute to receiver feedback.
            self.samples[-1]["heos"] = []
        if reading.get("on") is False:
            self.finished = True

    def heos_change(self, report):
        now = time.monotonic()
        if self.finished or now >= self.deadline:
            return False
        change = heos_fields(report)
        self.change_count += 1
        if self.change_count == self.MAX_CHANGES:
            change = {"state": "LIMIT"}
        self.last_change = {"at_ms": round((now - self.origin) * 1000), **change}
        self.samples[-1]["heos"].append(self.last_change)
        return self.change_count < self.MAX_CHANGES

    def export(self, recording):
        # The native exporter owns the receiver format and anonymizes input
        # names. Preserve its rows and add only the optional HEOS observations.
        if not self.heos_host:
            return recording
        rows = []
        for line, sample in zip(recording.splitlines(), self.samples, strict=True):
            row = {**json.loads(line), "heos": sample["heos"]}
            rows.append(json.dumps(row, separators=(",", ":")) + "\n")
        return "".join(rows)

    def status(self, owner):
        if owner != self.owner:
            return {"phase": "busy"}
        seconds = max(0, math.ceil(self.deadline - time.monotonic()))
        if not seconds:
            self.finished = True
        if self.finished:
            phase = "ready" if self.samples else "empty"
        else:
            phase = "recording" if self.samples else "waiting"
        result = {"phase": phase, "count": len(self.samples), "seconds": seconds}
        if self.heos_host:
            result["heos"] = {"count": self.change_count, "last": self.last_change}
        return result
