"""Report connected key capabilities. The firmware chooses the transport."""

from modules import ha_client
from modules.android_tv import ConnectionClosed, remote_keys

from ..errors import Problem, RemoteChanged, Unauthorized
from . import home_assistant as ha
from . import shield


def tv_inputs(devices):
    if devices.tv and devices.linked("tv", devices.profile.data.get("tv")):
        return devices.tv.inputs
    return {}


def api_keys(devices, roles, shown):
    # Receiver controls and LG ports work without a handset for the target.
    keys = {target: _device_keys(devices, target, shown) for target in {*roles, "receiver"}}
    keys["tv_inputs"] = tuple(tv_inputs(devices)) if shown.get("tv", {}).get("on") else ()
    return keys


def _device_keys(devices, role, shown):
    name = "denon" if role == "receiver" else role
    record = devices.profile.data.get(name)
    state = shown.get(name, {})
    if not devices.linked(name, record) or not state.get("on"):
        return ()
    if name == "tv" and devices.tv:
        return devices.tv.available_keys
    if name == "shield":
        # Choose the route for the displayed app. handset_sender cancels stale
        # presses before delivery, including a disconnect or a change back.
        return remote_keys.available_keys(state.get("app_id"))
    if name == "denon":
        return ("input", "volume_up", "volume_down", "mute", "compression", "menu")
    return ()


def handset_sender(devices, role, dispatch, dial):
    """Recheck the actual target, including the original equipment for IR."""
    tv = devices.tv
    pack, revision = dial.board.remotes, dial.link_revision

    async def send(action, shown):
        if dial.board.remotes is not pack or dial.link_revision != revision:
            raise RemoteChanged
        name = action["device"]
        if name == "home_assistant":
            # IR uses the pictured device's route, even if its API is offline.
            name = "denon" if role == "receiver" else role
        # A display refresh can take long enough for the equipment to change.
        # Losing an app or connection mid-press is not a reason to try IR.
        state = shown.get(name)
        if devices.pairing.pending or devices.readings().get(name) != state:
            raise RemoteChanged
        if name == "tv" and devices.tv is not tv:
            raise RemoteChanged
        if name == "shield":
            # A session revision changes on reconnect, power or app change,
            # even before the monitor publishes its next sample.
            try:
                live = shield.reading(devices.shield) if devices.shield else {}
            except ConnectionClosed:
                raise RemoteChanged from None
            if live.get("revision") != (state or {}).get("revision"):
                raise RemoteChanged
        return await dispatch(action, shown)

    return send


async def _ir_request(devices, wifi, operation, *args):
    name = "home_assistant"
    account = devices.profile.data.get(name)
    if not wifi or not devices.linked(name, account):
        raise Problem("Connect Home Assistant to use IR.")
    url, token = ha.saved_access(account, wifi)
    try:
        return await ha.request(operation(url, token, *args))
    except Unauthorized as error:
        devices.reject(name, account, error)
        raise


async def ir_catalog(devices, wifi, emitter=None):
    """The setup editor can ask for names, never send a key."""
    if emitter is None:
        return await _ir_request(devices, wifi, ha_client.read_remotes)
    return await _ir_request(devices, wifi, ha_client.read_ir_commands, emitter)


async def infrared(devices, wifi, action):
    delivery = await _ir_request(
        devices, wifi, ha_client.send_ir, action["destination"], action["group"], action["command"]
    )
    return {"delivery": delivery}
