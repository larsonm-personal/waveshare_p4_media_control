"""Report connected key capabilities. The firmware chooses the transport."""

from modules import ha_client
from modules.android_tv import remote_keys

from ..errors import Problem, Unauthorized
from . import home_assistant as ha


def api_keys(devices, role, shown):
    name = "denon" if role == "receiver" else role
    record = devices.profile.data.get(name)
    state = shown.get(name, {})
    if not devices.linked(name, record) or not state.get("on"):
        return ()
    if name == "tv" and devices.tv:
        return devices.tv.available_keys
    if name == "shield" and devices.shield:
        return remote_keys.available_keys(devices.shield, state["revision"])
    if name == "denon":
        return ("input", "volume_up", "volume_down", "mute")
    return ()


async def infrared(devices, wifi, action=None):
    name = "home_assistant"
    account = devices.profile.data.get(name)
    if not wifi or not devices.linked(name, account):
        raise Problem("Connect Home Assistant to use IR.")
    url, token = ha.saved_access(account, wifi)
    try:
        if action is None:
            return await ha.request(ha_client.read_remotes(url, token))
        status = await ha.request(
            ha_client.send_ir(url, token, action["destination"], action["group"], action["command"])
        )
        return {"delivery": status}
    except Unauthorized as error:
        devices.reject(name, account, error)
        raise
