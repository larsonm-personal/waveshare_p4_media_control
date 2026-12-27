"""A bounded report of P4 scene decisions and their adapter replies."""

import time
from collections import deque


class SceneHistory:
    def __init__(self):
        self.events = deque(maxlen=256)
        self.dropped = 0
        self.start = None
        self.run = 0

    def _append(self, run, event, **fields):
        now = time.monotonic_ns()
        if self.start is None:
            self.start = now
        if len(self.events) == self.events.maxlen:
            self.dropped += 1
        elapsed = (now - self.start) // 1_000_000
        self.events.append({"elapsed_ms": elapsed, "run": run, "event": event, **fields})

    def observe(self, previous, result):
        # Only the dedicated firmware sample is suitable for export. Scene
        # labels, error text, action targets and the display log can be private.
        current = result.get("scene")
        change = result.get("scene_change", {})
        same = previous and current and previous["run"] == current["run"]
        if previous and not same:
            if previous["state"] == "pending":
                self._append(self.run, "replaced" if current else "cancelled")
            elif previous["state"] == "confirmed" and (not current or change):
                self._append(self.run, "withdrawn", **change)
        if not current:
            return
        if not same:
            # P4 generation numbers can restart when the wheel is reloaded.
            self.run += 1
            self._append(self.run, "selected", slot=current["slot"])
        if "scene_sample" in result:
            self._append(self.run, "poll", **result["scene_sample"])
        if result.get("scene_disconnected"):
            self._append(self.run, "disconnected")
        if current["state"] != "pending" and (not same or previous["state"] != current["state"]):
            self._append(self.run, current["state"], **change)

    def delivery(self, run, outcome):
        if outcome not in ("sent", "uncertain", "unchanged", "blocked"):
            outcome = "unknown"
        self._append(run, "delivery", outcome=outcome)

    def report(self):
        return {"version": 1, "dropped": self.dropped, "events": list(self.events)}
