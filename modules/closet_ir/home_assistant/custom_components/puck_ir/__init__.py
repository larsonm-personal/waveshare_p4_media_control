"""Home Assistant adapter for named keys from a local IR pack."""

from homeassistant.auth.permissions.const import POLICY_CONTROL
from homeassistant.components import infrared
from homeassistant.const import STATE_UNAVAILABLE, __version__
from homeassistant.core import SupportsResponse
from homeassistant.exceptions import HomeAssistantError

DOMAIN = "puck_ir"


class Frame(infrared.InfraredCommand):
    def __init__(self, signal):
        super().__init__(modulation=signal["carrier_hz"])
        self.timings = signal["timings_us"]

    def get_raw_timings(self):
        return list(self.timings)


async def async_setup(hass, config):
    """Only the local operator can install waveforms and assign them to emitters."""
    packs = config[DOMAIN]

    async def can_control(call, entity):
        user = await hass.auth.async_get_user(call.context.user_id)
        return user is not None and user.permissions.check_entity(entity, POLICY_CONTROL)

    def unavailable(entity):
        state = hass.states.get(entity)
        return state is None or state.state == STATE_UNAVAILABLE

    async def list_commands(call):
        """List names for one authorized emitter without constructing or sending a frame."""
        entity = call.data.get("entity_id")
        if not isinstance(entity, str) or call.context.user_id is None or not await can_control(call, entity):
            return {"error": "denied"}
        if entity not in infrared.async_get_emitters(hass):
            return {"error": "not_emitter"}
        if entity not in packs:
            return {"error": "no_pack"}
        return {
            "entity_id": entity,
            "ha_version": __version__,
            "unavailable": unavailable(entity),
            "devices": {device: sorted(keys) for device, keys in packs[entity].items()},
        }

    async def send(call):
        data = call.data
        try:
            entity = data["entity_id"]
            signal = packs[entity][data["device"]][data["command"]]
        except (KeyError, TypeError):
            raise HomeAssistantError("No such key on this IR emitter") from None
        if call.context.user_id is not None and not await can_control(call, entity):
            raise HomeAssistantError("IR control denied")
        # The emitter can disappear while the account check awaits a reply.
        if entity not in infrared.async_get_emitters(hass) or unavailable(entity):
            raise HomeAssistantError("IR emitter unavailable")
        await infrared.async_send_command(hass, entity, Frame(signal), call.context)

    hass.services.async_register(
        DOMAIN, "list_commands", list_commands, supports_response=SupportsResponse.ONLY
    )
    hass.services.async_register(DOMAIN, "send_command", send)
    return True
