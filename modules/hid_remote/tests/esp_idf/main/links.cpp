// No radio. Supply synthetic GAP connections and observe notifications before transport.
#include <nimble_player.h>
#include <keyboard.h>
#include <examples/example_keyboard.h>
#include <esp_hidd.h>
#include <host/ble_hs.h>
#include <cstdio>

namespace {
constexpr uint16_t phone = 0, clicker = 7, shield = 9;
constexpr ble_addr_t shieldId{BLE_ADDR_RANDOM, {6, 5, 4, 3, 2, 0xc0}};
constexpr ble_addr_t phoneId{BLE_ADDR_RANDOM, {1, 2, 3, 4, 5, 0xc0}};
constexpr ble_addr_t clickerId{BLE_ADDR_RANDOM, {6, 7, 8, 9, 0, 0xc0}};
bool encrypted = true;
ble_gap_event_fn* listener;
void* listenerArg;
bool watching;

struct Notification {
    uint16_t connection, attribute;
    uint8_t payload;
};
Notification last{};
unsigned count;
} // namespace

void watchDeviceListener() {
    watching = true;
}

extern "C" int __real_ble_gap_event_listener_register(ble_gap_event_listener*, ble_gap_event_fn*, void*);
extern "C" int __wrap_ble_gap_event_listener_register(ble_gap_event_listener* item, ble_gap_event_fn* fn,
                                                      void* arg) {
    if (watching) {
        listener = fn;
        listenerArg = arg;
        watching = false;
    }
    return __real_ble_gap_event_listener_register(item, fn, arg);
}

extern "C" int __wrap_ble_gap_conn_find(uint16_t handle, ble_gap_conn_desc* out) {
    if (handle != phone && handle != clicker && handle != shield)
        return BLE_HS_ENOTCONN;
    *out = {};
    out->conn_handle = handle;
    out->role = handle == clicker ? BLE_GAP_ROLE_MASTER : BLE_GAP_ROLE_SLAVE;
    out->peer_id_addr = handle == phone ? phoneId : handle == shield ? shieldId : clickerId;
    out->sec_state.encrypted = encrypted;
    out->sec_state.bonded = true;
    return 0;
}

extern "C" int __wrap_ble_gatts_notify_custom(uint16_t connection, uint16_t attribute, os_mbuf* om) {
    uint8_t payload = 0;
    const bool valid = OS_MBUF_PKTLEN(om) == 1 && os_mbuf_copydata(om, 0, 1, &payload) == 0;
    os_mbuf_free_chain(om);
    if (!valid)
        return BLE_HS_EINVAL;
    last = {connection, attribute, payload};
    ++count;
    return 0;
}

namespace {
void connectPeer(uint16_t handle) {
    ble_gap_event e{};
    e.type = BLE_GAP_EVENT_CONNECT;
    e.connect.conn_handle = handle;
    listener(&e, listenerArg);
}

ble_gap_event disconnectPeer(uint16_t handle) {
    ble_gap_event e{};
    e.type = BLE_GAP_EVENT_DISCONNECT;
    ble_gap_conn_find(handle, &e.disconnect.conn);
    listener(&e, listenerArg);
    return e;
}

ble_gap_event subscription(uint16_t connection, uint16_t input, bool enabled = true) {
    ble_gap_event e{};
    e.type = BLE_GAP_EVENT_SUBSCRIBE;
    e.subscribe.conn_handle = connection;
    e.subscribe.attr_handle = input;
    e.subscribe.cur_notify = enabled;
    return e;
}

bool checkPlayer(uint16_t input, bool clickerFirst) {
    using namespace media_keys;
    if (clickerFirst)
        connectPeer(clicker);
    connectPeer(phone);
    NimblePlayer player(1, phone, input, phoneId);
    const auto subscribed = subscription(phone, input);
    const auto start = count;
    auto sent = [&](unsigned total, uint8_t value) {
        return count == start + total && last.connection == phone && last.attribute == input &&
               last.payload == value;
    };

    // A restored subscription can precede encryption. The first report is neutral.
    encrypted = false;
    player.event(subscribed);
    if (player.ready() || count != start)
        return false;
    encrypted = true;
    ble_gap_event secured{};
    secured.type = BLE_GAP_EVENT_ENC_CHANGE;
    secured.enc_change.conn_handle = phone;
    player.event(secured);
    if (!player.ready() || !sent(1, 0))
        return false;
    if (!clickerFirst)
        connectPeer(clicker);

    Router keys;
    keys.route(player.ready());
    if (!player.send(keys.keypad(Key::playPause)) || !sent(2, 1))
        return false;
    player.event(subscription(clicker, input));
    player.event(subscription(phone, input + 1, false));
    player.event(subscribed);
    if (!sent(2, 1))
        return false;
    if (clickerFirst) {
        // Losing the player mid-press cancels routing. A reused handle gets a new token.
        player.event(disconnectPeer(phone));
        if (player.ready() || player.send(keys.route(0)))
            return false;
        connectPeer(phone);
        NimblePlayer next(2, phone, input, phoneId);
        next.event(subscribed);
        keys.route(next.ready());
        if (!next.ready() || !sent(3, 0) || keys.keypad(Key::playPause) || keys.keypad(Key::up))
            return false;
        if (next.send({1, Key::next}) || !sent(3, 0))
            return false;
        next.event(subscription(phone, input, false));
        if (next.ready() || next.send({2, Key::next}))
            return false;
        next.event(disconnectPeer(phone));
        disconnectPeer(clicker);
    } else {
        // Losing the clicker releases the key to the same phone. Local taps still work.
        player.event(disconnectPeer(clicker));
        if (!player.send(keys.keypad(Key::up)) || !sent(3, 0))
            return false;
        const auto tap = keys.tap(Key::next);
        if (!player.send(tap[0]) || !sent(4, 2) || !player.send(tap[1]) || !sent(5, 0))
            return false;
        player.event(disconnectPeer(phone));
    }
    return true;
}

bool checkNavigation(uint16_t mediaHandle, uint16_t navigationHandle) {
    using namespace media_keys;
    connectPeer(phone);
    connectPeer(shield);
    connectPeer(clicker); // Reuse the input connection for a keyboard.
    NimblePlayer nav(3, shield, navigationHandle, shieldId, navigationId);
    NimblePlayer media(3, shield, mediaHandle, shieldId);
    const auto start = count;
    auto sent = [&](unsigned total, uint8_t value) {
        return count == start + total && last.connection == shield && last.attribute == navigationHandle &&
               last.payload == value;
    };
    nav.event(subscription(phone, navigationHandle));
    nav.event(subscription(clicker, navigationHandle));
    nav.event(subscription(shield, mediaHandle));
    if (nav.ready() || count != start)
        return false;
    nav.event(subscription(shield, navigationHandle));
    if (!sent(1, 0) || nav.send(Report{3, Key::next}))
        return false;
    media.event(subscription(shield, mediaHandle));
    if (!media.ready() || last.attribute != mediaHandle || last.payload != 0)
        return false;

    Keyboard keyboard;
    if (!keyboard.open(example_keyboard::array, sizeof example_keyboard::array))
        return false;
    const uint8_t right[8] = {0, 0, 0x4f};
    const auto key = keyboard.input(0, right, sizeof right);
    if (!key || key->usage != 0x4f)
        return false;
    NavigationKeys keys;
    keys.route(nav.ready());
    const auto press = keys.press(NavigationKey::right, 0);
    if (media.send(press) || !nav.send(press) || !sent(3, 8))
        return false;
    disconnectPeer(clicker);
    keyboard.close();
    if (!nav.send(keys.release()) || !sent(4, 0))
        return false;
    const auto held = keys.press(NavigationKey::left, 50);
    if (!nav.send(held) || !sent(5, 4))
        return false;
    nav.event(disconnectPeer(shield));
    if (nav.ready() || nav.send(keys.route(0)))
        return false;
    connectPeer(shield); // Same GAP handle, new application token.
    NimblePlayer next(4, shield, navigationHandle, shieldId, navigationId);
    next.event(subscription(shield, navigationHandle));
    keys.route(next.ready());
    if (!sent(6, 0) || next.send(held) || keys.tick(2000) || keys.release())
        return false;
    unsigned total = 6;
    for (const auto button : {NavigationKey::select, NavigationKey::back, NavigationKey::home}) {
        if (!next.send(keys.press(button, 2100)) || !sent(++total, static_cast<uint8_t>(button)) ||
            !next.send(keys.release()) || !sent(++total, 0))
            return false;
    }
    next.event(disconnectPeer(shield));
    disconnectPeer(phone);
    return true;
}
} // namespace

bool checkLinks(esp_hidd_dev_t* device, uint16_t firstHandle) {
    using namespace media_keys;
    if (!listener || !firstHandle)
        return false;
    // Inspect the value handles chosen by ESP-IDF for each report ID.
    const auto sample = [&](uint8_t id) -> Notification {
        const auto before = count;
        uint8_t up = 0;
        if (esp_hidd_dev_input_set(device, 0, id, &up, 1) != ESP_OK || count != before + 1 || last.payload)
            return {};
        return last;
    };
    connectPeer(phone);
    const auto nav = sample(navigationId);
    const auto media = sample(reportId);
    const auto navigationHandle = nav.attribute;
    const auto inputHandle = media.attribute;
    if (nav.connection != phone || media.connection != phone || !inputHandle || !navigationHandle ||
        inputHandle == navigationHandle || (firstHandle != inputHandle && firstHandle != navigationHandle))
        return false;
    std::printf("HID report handles: media %u, navigation %u\n", inputHandle, navigationHandle);
    connectPeer(clicker);
    const auto afterClicker = sample(reportId);
    if (afterClicker.attribute != inputHandle)
        return false;
    std::printf("HID SDK phone then clicker: report target %s\n",
                afterClicker.connection == phone ? "phone" : "clicker");
    disconnectPeer(clicker);
    std::printf("HID SDK clicker left: device %s\n",
                esp_hidd_dev_connected(device) ? "connected" : "disconnected");
    disconnectPeer(phone);

    connectPeer(clicker);
    connectPeer(phone);
    const auto afterPhone = sample(reportId);
    if (afterPhone.attribute != inputHandle || afterPhone.connection != phone)
        return false;
    std::puts("HID SDK clicker then phone: report target phone");
    const auto before = count;
    media_keys::NimblePlayer wrongIdentity(1, phone, inputHandle, clickerId);
    media_keys::NimblePlayer wrongRole(2, clicker, inputHandle, clickerId);
    wrongIdentity.event(subscription(phone, inputHandle));
    wrongRole.event(subscription(clicker, inputHandle));
    if (wrongIdentity.ready() || wrongRole.ready() || count != before)
        return false;
    std::puts("HID ignored wrong identity and central link");
    disconnectPeer(phone);
    disconnectPeer(clicker);

    if (!checkPlayer(inputHandle, false))
        return false;
    std::puts("HID player phone first: held key released to phone after clicker loss");
    if (!checkPlayer(inputHandle, true))
        return false;
    std::puts("HID player clicker first: neutral only on phone reconnect, no replay");
    if (!checkNavigation(inputHandle, navigationHandle))
        return false;
    std::puts("HID Shield navigation: distinct subscription, release and reconnect passed");
    return true;
}
