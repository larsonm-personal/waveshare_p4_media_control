# Home Assistant state observer

Use this small C++17 library to decode a response for one Home Assistant entity and schedule the next read. A caller supplies the entity ID, the HTTP result and monotonic timestamps. There is no network client, UI, device list or token store here. The caller decides which ID to read next.

## Standalone build

With CMake 3.24+ and a C++17 compiler, run these commands from this directory in the checkout.

```sh
cmake -S . -B build
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

A C++17 parent can use `add_subdirectory(modules/ha_observer)` and link `ha_observer`. Supply `nlohmann_json::nlohmann_json` first or install the nlohmann/json CMake package. The dependency is private. An exported module needs no puck build scripts. In this checkout, the [central pin](../../third_party/versions.json) supplies [nlohmann/json 3.12.0](https://github.com/nlohmann/json/releases/tag/v3.12.0) (MIT). See the [external consumer](../../docs/module-reuse.md#headless-receiver-example).

## One observation

```cpp
#include "ha_observer.h"
#include <cassert>

int main() {
    ha::Entity item("media_player.example");
    assert(item.due(100));
    const auto json = R"({"entity_id":"media_player.example","state":"playing",
                          "attributes":{"volume_level":0.4,"media_title":"Sample"}})";
    item.record(ha::decode(item.id, 200, json), 100, 300);
    const auto* reading = item.current(500);
    assert(reading && reading->title == "Sample");
    assert(item.nextPoll() == 5300);
}
```

## Caller contract

- Keep one `Entity` per configured source. Use one outstanding read per entity. Call `record` on the owner thread when a response arrives. Times are milliseconds. Use the dispatch time for freshness and completion time for the next deadline.
- Use `decode` for an HTTP reply and `{ha::Outcome::retry, "Timed out"}` for a transport timeout. A mismatched ID or HTTP 404 stops that entity. A redirect, rejected credentials or other permanent HTTP error returns `stopSession`. The caller must then stop the whole session. Never follow redirects.
- Successful reads become due again after five seconds. A transport error, invalid JSON, HTTP 408, 429 or server error clears this entity and allows another attempt after two seconds, then four. The third consecutive failure stops it. Only an explicit `retry()` reopens an exhausted budget. A successful read resets the count.
- Check `current(now)` on display ticks, including while awaiting a reply. Data expires 12 seconds after dispatch. The returned pointer is valid until the next update or a move of the entity. A literal state such as `unavailable` is a valid report. The caller decides how to present it. Missing data gives no evidence of power state.
- `State` contains the reported state, source, sound mode, title, optional normalized level and optional mute. The title falls back to the app name. No conversion to dB is implied. The optional `State::media` holds position and duration in milliseconds plus the reported update timestamp. Both numeric [media attributes](https://contributors.home-assistant.io/core/entities/media-player/#current-media) must be present and the position must fall within a positive duration. The host decides when to advance the clock and which player to show. Keep physical power interlocks independent of this display's expiry policy.
