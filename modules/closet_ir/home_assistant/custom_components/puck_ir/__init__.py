"""Home Assistant adapter for named keys from a local IR pack."""

from homeassistant.auth.permissions.const import POLICY_CONTROL
from homeassistant.components import infrared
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

    async def send(call):
        data = call.data
        try:
            entity = data["entity_id"]
            signal = packs[entity][data["device"]][data["command"]]
        except (KeyError, TypeError):
            raise HomeAssistantError("No such key on this IR emitter") from None
        if call.context.user_id is not None:
            user = await hass.auth.async_get_user(call.context.user_id)
            if user is None or not user.permissions.check_entity(entity, POLICY_CONTROL):
                raise HomeAssistantError("IR control denied")
        await infrared.async_send_command(hass, entity, Frame(signal), call.context)

    hass.services.async_register(DOMAIN, "send_command", send)
    return True
