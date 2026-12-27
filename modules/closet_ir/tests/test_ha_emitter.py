"""Check the optional HA service against a recording infrared component."""

import runpy
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import AsyncMock, Mock, patch

ADAPTER = Path(__file__).parents[1] / "home_assistant/custom_components/puck_ir/__init__.py"


class FakeCommand:
    def __init__(self, *, modulation):
        self.modulation = modulation


class EmitterTests(unittest.IsolatedAsyncioTestCase):
    async def test_one_permitted_command(self):
        send = AsyncMock()
        infrared = SimpleNamespace(InfraredCommand=FakeCommand, async_send_command=send)
        imports = {
            "homeassistant.auth.permissions.const": SimpleNamespace(POLICY_CONTROL="control"),
            "homeassistant.components": SimpleNamespace(infrared=infrared),
            "homeassistant.exceptions": SimpleNamespace(HomeAssistantError=ValueError),
        }
        with patch.dict(sys.modules, imports):
            setup = runpy.run_path(str(ADAPTER))["async_setup"]
        hass = Mock()
        user = Mock()
        hass.auth.async_get_user = AsyncMock(return_value=user)
        ir = {"carrier_hz": 38000, "timings_us": [380, -400, 500]}
        await setup(hass, {"puck_ir": {"infrared.den": {"disc": {"play": ir}}}})
        domain, action, press = hass.services.async_register.call_args.args
        self.assertEqual((domain, action), ("puck_ir", "send_command"))
        call = SimpleNamespace(
            context=SimpleNamespace(user_id="puck"),
            data={"entity_id": "infrared.den", "device": "disc", "command": "play"},
        )
        await press(call)
        user.permissions.check_entity.assert_called_once_with("infrared.den", "control")
        frame = send.await_args.args[2]
        self.assertEqual(frame.modulation, 38000)
        self.assertEqual(frame.get_raw_timings(), ir["timings_us"])
        user.permissions.check_entity.return_value = False
        with self.assertRaisesRegex(ValueError, "denied"):
            await press(call)
        call.data["entity_id"] = "infrared.other"
        with self.assertRaisesRegex(ValueError, "No such key"):
            await press(call)
        send.assert_awaited_once_with(hass, "infrared.den", frame, call.context)
