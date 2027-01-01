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
    async def asyncSetUp(self):
        self.send = AsyncMock()
        infrared = SimpleNamespace(
            InfraredCommand=FakeCommand,
            async_send_command=self.send,
            async_get_emitters=lambda _: ["infrared.den", "infrared.spare", "infrared.empty"],
        )
        self.infrared = infrared
        imports = {
            "homeassistant.auth.permissions.const": SimpleNamespace(POLICY_CONTROL="control"),
            "homeassistant.components": SimpleNamespace(infrared=infrared),
            "homeassistant.const": SimpleNamespace(__version__="2026.11.0", STATE_UNAVAILABLE="unavailable"),
            "homeassistant.core": SimpleNamespace(SupportsResponse=SimpleNamespace(ONLY="only")),
            "homeassistant.exceptions": SimpleNamespace(HomeAssistantError=ValueError),
        }
        with patch.dict(sys.modules, imports):
            setup = runpy.run_path(str(ADAPTER))["async_setup"]
        self.hass = Mock()
        self.user = Mock()
        self.hass.auth.async_get_user = AsyncMock(return_value=self.user)
        self.hass.states.get.return_value.state = "unknown"
        self.ir = {"carrier_hz": 38000, "timings_us": [380, -400, 500]}
        packs = {
            "infrared.den": {"disc": {"play": self.ir, "pause": self.ir}},
            "infrared.spare": {"other": {"Home": self.ir}},
        }
        await setup(self.hass, {"puck_ir": packs})
        services = {call.args[1]: call for call in self.hass.services.async_register.call_args_list}
        self.assertEqual(services["list_commands"].kwargs["supports_response"], "only")
        self.list_commands = services["list_commands"].args[2]
        domain, action, self.press = services["send_command"].args
        self.assertEqual((domain, action), ("puck_ir", "send_command"))
        self.call = SimpleNamespace(
            context=SimpleNamespace(user_id="puck"), data={"entity_id": "infrared.den"}
        )

    async def test_list_one_pack_without_sending(self):
        self.assertEqual(
            await self.list_commands(self.call),
            {
                "entity_id": "infrared.den",
                "ha_version": "2026.11.0",
                "unavailable": False,
                "devices": {"disc": ["pause", "play"]},
            },
        )
        self.user.permissions.check_entity.assert_called_once_with("infrared.den", "control")
        self.hass.states.get.return_value.state = "unavailable"
        self.call.data["entity_id"] = "infrared.spare"
        result = await self.list_commands(self.call)
        self.assertTrue(result["unavailable"])
        self.assertEqual(result["devices"], {"other": ["Home"]})
        self.send.assert_not_awaited()

    async def test_list_requires_control_and_a_configured_emitter(self):
        for entity, reason in (("infrared.empty", "no_pack"), ("infrared.receiver", "not_emitter")):
            self.call.data["entity_id"] = entity
            self.assertEqual(await self.list_commands(self.call), {"error": reason})
        self.call.data["entity_id"] = "infrared.den"
        self.user.permissions.check_entity.return_value = False
        self.assertEqual(await self.list_commands(self.call), {"error": "denied"})
        self.send.assert_not_awaited()

    async def test_emitter_lost_during_authorization_is_not_sent_or_retried(self):
        self.call.data.update(device="disc", command="play")
        for loss in ("unavailable", "missing", "not_emitter"):
            with self.subTest(loss=loss):
                self.infrared.async_get_emitters = lambda _: ["infrared.den"]
                self.hass.states.get.return_value = SimpleNamespace(state="unknown")

                async def authorize(_user, change=loss):
                    if change == "not_emitter":
                        self.infrared.async_get_emitters = lambda _: []
                    elif change == "missing":
                        self.hass.states.get.return_value = None
                    else:
                        self.hass.states.get.return_value.state = "unavailable"
                    return self.user

                self.hass.auth.async_get_user.side_effect = authorize
                with self.assertRaisesRegex(ValueError, "unavailable"):
                    await self.press(self.call)
                self.send.assert_not_awaited()
        self.hass.auth.async_get_user.side_effect = None
        self.infrared.async_get_emitters = lambda _: ["infrared.den"]
        self.hass.states.get.return_value = SimpleNamespace(state="unknown")
        await self.press(self.call)
        self.send.assert_awaited_once()

    async def test_one_permitted_command(self):
        self.call.data.update(device="disc", command="play")
        await self.press(self.call)
        self.user.permissions.check_entity.assert_called_once_with("infrared.den", "control")
        frame = self.send.await_args.args[2]
        self.assertEqual(frame.modulation, 38000)
        self.assertEqual(frame.get_raw_timings(), self.ir["timings_us"])
        self.user.permissions.check_entity.return_value = False
        with self.assertRaisesRegex(ValueError, "denied"):
            await self.press(self.call)
        self.call.data["entity_id"] = "infrared.other"
        with self.assertRaisesRegex(ValueError, "No such key"):
            await self.press(self.call)
        self.send.assert_awaited_once_with(self.hass, "infrared.den", frame, self.call.context)
