#include "nimble_player.h"
#include <host/ble_hs.h>

namespace media_keys {
bool NimblePlayer::trusted() const {
    ble_gap_conn_desc peer{};
    return ble_gap_conn_find(connection, &peer) == 0 && peer.role == BLE_GAP_ROLE_SLAVE &&
           peer.sec_state.encrypted && peer.sec_state.bonded &&
           ble_addr_cmp(&peer.peer_id_addr, &identity) == 0;
}

bool NimblePlayer::notify(uint8_t payload) const {
    auto* bytes = ble_hs_mbuf_from_flat(&payload, 1);
    // NimBLE consumes the buffer on either outcome.
    return bytes && ble_gatts_notify_custom(connection, input, bytes) == 0;
}

void NimblePlayer::event(const ble_gap_event& gap) {
    switch (gap.type) {
    case BLE_GAP_EVENT_DISCONNECT:
        if (gap.disconnect.conn.conn_handle == connection) {
            connection = BLE_HS_CONN_HANDLE_NONE;
            subscribed = primed = false;
        }
        return;
    case BLE_GAP_EVENT_SUBSCRIBE:
        if (gap.subscribe.conn_handle != connection || gap.subscribe.attr_handle != input)
            return;
        subscribed = gap.subscribe.cur_notify;
        break;
    case BLE_GAP_EVENT_ENC_CHANGE:
        if (gap.enc_change.conn_handle != connection)
            return;
        if (gap.enc_change.status) {
            primed = false;
            return;
        }
        break;
    case BLE_GAP_EVENT_IDENTITY_RESOLVED:
        if (gap.identity_resolved.conn_handle != connection)
            return;
        break;
    default:
        return;
    }

    // A restored subscription may arrive before the encrypted link is ready.
    // Start with all keys up. A second event must not release a held key.
    if (!subscribed || !token || !trusted())
        primed = false;
    else if (!primed)
        primed = notify(0);
}

bool NimblePlayer::send(uint8_t report, Link destination, uint8_t value) {
    if (report != id || !destination || destination != ready())
        return false;
    primed = trusted() && notify(value);
    return primed;
}
} // namespace media_keys
