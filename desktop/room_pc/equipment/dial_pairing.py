"""Translate the P4's pairing requests using the normal discovery and enrollment adapters."""

import asyncio
import secrets

from ..errors import Problem, SettingsError
from . import discovery


class DialPairing:
    """One search on the shared dial. Keep addresses and approvals with the initiating session."""

    def __init__(self, room):
        self.room = room
        self.task = None
        self.owner = None
        self.results = {}

    def cancel(self):
        if self.task and not self.task.done():
            self.task.cancel()
        self.task = None
        self.results = {}
        self.owner = None

    def handle(self, request, owner):
        op = request["op"]
        if op == "cancel":
            self.cancel()
            return None
        device = request["device"]
        if op == "form":
            return device
        if op == "find":
            self.cancel()
            self.owner = owner
        self.task = asyncio.create_task(self._run(request, owner))
        return None

    async def _run(self, request, owner):
        room = self.room
        dial = room.dial
        task = asyncio.current_task()
        try:
            if request["op"] == "find":
                reply = await self._find(request["device"], owner)
            else:
                reply = await self._connect(request, owner)
        except (Problem, TimeoutError, OSError, ValueError):
            reply = {"error": "Check device and Wi-Fi"}
        except Exception:
            # Library errors can contain private connection details.
            reply = {"error": "Connection failed"}
        async with dial.lock:
            if self.task is not task or room.dial is not dial or dial.page != "pairing":
                return
            readings = room.devices.readings()
            try:
                frame = await dial.board.request({"pairing": reply, "readings": readings})
                dial.publish(frame, readings)
            except SettingsError:
                dial.current = None

    async def _find(self, device, owner):
        wifi = await self.room.wifi()
        self.room.check_pairing_access(owner)
        devices, failed = await discovery.scan(wifi, device)
        self.room.check_pairing_access(owner)
        if device in failed:
            return {"error": "Search failed"}
        # Keep addresses here. The dial confirms an opaque ID scoped to this search,
        # even if two devices share a name or their order changes.
        results = {secrets.token_hex(8): item for item in devices}
        matches = [
            {"id": key, "label": item["name"], "note": "IP ending in ." + item["host"].split(".")[-1]}
            for key, item in results.items()
        ]
        if self.task is asyncio.current_task():
            self.results = results
        return {"matches": matches}

    async def _connect(self, request, owner):
        device = request["device"]
        item = self.results.get(request["id"])
        if self.owner != owner or item is None or item["device"] != device:
            return {"error": "Search again"}
        saved = self.room.devices.saved_addresses().get(device)
        if saved and saved != item["host"]:
            return {"error": "Review change in form"}

        # The regular pairing path checks the session and address again after
        # the model read or TV prompt. It leaves the working link up until then.
        form = {"host": item["host"], "attempt": secrets.token_hex(12)}
        if device == "denon":
            form["model"] = item["model"]
        await self.room.pair(device, form, device if device == "tv" else None, owner)
        return {"saved": True}
