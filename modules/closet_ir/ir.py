"""Read captured IR frames and submit individual transmissions over ESPHome."""

import json

from .waveform import checked_signal


class Node:
    """Connect to one named ESPHome IR proxy using the caller's key."""

    def __init__(self, expected_name, key, *, host=None):
        if not key:
            raise ValueError("An ESPHome encryption key is required")
        if not expected_name.strip():
            raise ValueError("An expected ESPHome node name is required")
        from aioesphomeapi import APIClient

        self.client = APIClient(
            host or f"{expected_name}.local", 6053, noise_psk=key, expected_name=expected_name
        )

    async def __aenter__(self):
        from aioesphomeapi import BadNameAPIError

        try:
            await self.client.connect(login=True)
        except BadNameAPIError as error:
            raise RuntimeError("Unexpected ESPHome node. Check the address and expected name.") from error
        try:
            self.entities, services = await self.client.list_entities_services()
            self.services = {s.name: s for s in services}
            return self
        except BaseException:
            await self.client.disconnect()
            raise

    async def __aexit__(self, *args):
        await self.client.disconnect()

    async def call(self, name, **args):
        service = self.services.get("ir_" + name)
        if not service:
            raise RuntimeError(f"Missing ir_{name}. Check the history package on this node.")
        reply = await self.client.execute_service(service, args, return_response=True)
        if not reply or not reply.success:
            raise RuntimeError(reply.error_message if reply else "No reply")
        return json.loads(reply.response_data)

    async def frame(self, capture_id=None):
        first = (
            await self.call("latest")
            if capture_id is None
            else await self.call("get", capture_id=capture_id, offset=0)
        )
        if "error" in first:
            return first
        length = first.get("length")
        if type(length) is not int or not 1 <= length <= 7168:
            raise RuntimeError("Invalid capture length")
        if "boot" not in first or "id" not in first:
            raise RuntimeError("Missing capture identity")
        timings = []
        page = first
        while True:
            if page.get("boot") != first["boot"] or page.get("id") != first["id"]:
                raise RuntimeError("Capture expired during read")
            part = page.get("timings_us")
            if page.get("length") != length or not isinstance(part, list) or not part:
                raise RuntimeError("Incomplete timing page")
            timings.extend(part)
            offset = page.get("next_offset")
            if offset == -1 and len(timings) == length:
                return {**first, "timings_us": timings, "next_offset": -1}
            if offset != len(timings) or offset >= length:
                raise RuntimeError("Invalid timing page")
            page = await self.call("get", capture_id=first["id"], offset=len(timings))
            if "error" in page:
                raise RuntimeError(f"Capture read failed: {page['error']}")

    def require_transmitter(self):
        from aioesphomeapi.model import InfraredCapability, InfraredInfo

        outputs = [
            e
            for e in self.entities
            if isinstance(e, InfraredInfo) and e.capabilities & InfraredCapability.TRANSMITTER
        ]
        if len(outputs) != 1:
            raise RuntimeError("Expected exactly one infrared transmitter")
        return outputs[0]

    def transmit(self, signal):
        signal = checked_signal(signal)
        tx = self.require_transmitter()
        self.client.infrared_rf_transmit_raw_timings(
            key=tx.key,
            device_id=tx.device_id,
            carrier_frequency=signal["carrier_hz"],
            timings=signal["timings_us"],
            repeat_count=1,
        )
