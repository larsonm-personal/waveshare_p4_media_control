"""Pending equipment prompts. The saved room stays live until approval."""

import asyncio
from contextlib import contextmanager
from dataclasses import dataclass

from ..errors import Problem

# These are the user-facing waits. Network requests have their own short timeouts.
SECONDS = {"tv": 150, "shield": 120, "home_assistant": 300}
START = {"tv": "tv", "shield-start": "shield", "switches": "home_assistant"}
FOLLOW_UP = {"shield": "shield", "assign": "home_assistant", "check-links": "home_assistant"}


@dataclass
class Prompt:
    owner: str | None
    attempt: str
    task: asyncio.Task | None = None
    timer: asyncio.TimerHandle | None = None


class Pairings:
    """One prompt per device. A delayed reply or Cancel must match the same attempt."""

    def __init__(self, devices):
        self.devices = devices
        self.pending = {}

    def discard(self, device):
        prompt = self.pending.pop(device, None)
        if not prompt:
            return
        if prompt.timer:
            prompt.timer.cancel()
        if prompt.task and prompt.task is not asyncio.current_task():
            prompt.task.cancel()
        if device == "shield":
            self.devices.pairing.cancel()
        elif device == "home_assistant":
            self.devices.candidate = None

    def clear(self, owner=None):
        for device, prompt in list(self.pending.items()):
            if owner is None or prompt.owner == owner:
                self.discard(device)

    def match(self, device, attempt, owner):
        prompt = self.pending.get(device)
        if not prompt or prompt.owner != owner or prompt.attempt != attempt:
            raise Problem("Pairing ended or changed. Start again.")
        return prompt

    def cancel(self, device, attempt, owner):
        self.match(device, attempt, owner)
        self.discard(device)

    @contextmanager
    def request(self, action, attempt, owner, authorize):
        if not isinstance(attempt, str) or not 1 <= len(attempt) <= 64:
            raise Problem("Start pairing again.")
        if action in START:
            device = START[action]
            self.discard(device)
            prompt = self.pending[device] = Prompt(owner, attempt)
        else:
            device = FOLLOW_UP[action]
            prompt = self.match(device, attempt, owner)
            if prompt.task:
                raise Problem("Already checking this request.")
        prompt.task = asyncio.current_task()

        def check():
            if self.pending.get(device) is not prompt:
                raise Problem("Pairing cancelled or expired.")
            authorize()

        def expire():
            prompt.timer = asyncio.get_running_loop().call_later(SECONDS[device], self.discard, device)

        if device == "tv":
            expire()
        # Checking a selection or correcting it after an error keeps the
        # original deadline. Only a successful save consumes the token.
        keep = action in ("assign", "check-links")
        try:
            yield check
            keep = action == "check-links"
            if action in ("switches", "shield-start"):
                check()
                expire()
                keep = True
        except asyncio.CancelledError:
            if self.pending.get(device) is prompt:
                raise
            raise Problem("Pairing cancelled or expired.") from None
        finally:
            prompt.task = None
            if not keep and self.pending.get(device) is prompt:
                self.discard(device)
