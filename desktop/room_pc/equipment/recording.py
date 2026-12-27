"""One bounded observation of the regular Denon watch. No network or disk access."""

import math
import time


class DenonRecording:
    WAIT_SECONDS = 600
    RECORD_SECONDS = 60

    def __init__(self, owner):
        self.owner = owner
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
        if reading.get("on") is False:
            self.finished = True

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
        return {"phase": phase, "count": len(self.samples), "seconds": seconds}
