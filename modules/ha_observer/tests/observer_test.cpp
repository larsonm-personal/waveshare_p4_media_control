#include "ha_observer.h"
#include <iostream>
#include <stdexcept>

#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        if (!(expr))                                                                                         \
            throw std::runtime_error(#expr);                                                                 \
    } while (false)

int main() {
    using namespace ha;
    try {
        Entity receiver("media_player.example"), player("media_player.stream");
        const auto valid = decode(receiver.id, 200, R"({"entity_id":"media_player.example","state":"on",
            "attributes":{"volume_level":0,"is_volume_muted":false,"sound_mode":"Stereo"}})");
        CHECK(valid.outcome == Outcome::ok && valid.value.volume == 0.0 && valid.value.muted == false);
        CHECK(valid.value.soundMode == "Stereo" && !valid.value.media);
        const auto media = decode(player.id, 200, R"({"entity_id":"media_player.stream","state":"playing",
            "attributes":{"media_position":12.5,"media_duration":50,"media_position_updated_at":"2026-03-01T00:00:00Z"}})");
        CHECK(media.value.media && media.value.media->position == 12500 &&
              media.value.media->duration == 50000);
        CHECK(media.value.media->updatedAt == "2026-03-01T00:00:00Z");
        const auto live = decode(player.id, 200, R"({"entity_id":"media_player.stream","state":"playing",
            "attributes":{"media_position":10,"media_duration":0}})");
        CHECK(live.outcome == Outcome::ok && !live.value.media);
        CHECK(decode(player.id, 200, R"({"entity_id":"wrong","state":"idle"})").outcome ==
              Outcome::stopEntity);
        CHECK(decode(player.id, 404, "").outcome == Outcome::stopEntity);
        CHECK(decode(player.id, 401, "").outcome == Outcome::stopSession);
        CHECK(decode(player.id, 302, "").outcome == Outcome::stopSession);

        // A slow read gets no extra lifetime just because the response was late.
        receiver.record(valid, 100, 1300);
        CHECK(receiver.current(12099) && !receiver.current(12100));
        CHECK(!receiver.due(6299) && receiver.due(6300));
        receiver.record(valid, 13000, 25000);
        CHECK(!receiver.current(25000) && receiver.outcome() == Outcome::retry);

        // Retry only the failing entity. A success resets its attempt budget.
        player.record(decode(player.id, 200, "{"), 1, 100);
        CHECK(!player.due(2099) && player.due(2100));
        player.record(decode(player.id, 503, ""), 2100, 2300);
        CHECK(!player.due(6299) && player.due(6300));
        player.record(decode(player.id, 200, R"({"entity_id":"media_player.stream","state":"paused"})"), 6300,
                      6320);
        CHECK(player.failures() == 0 && player.current(6320)->state == "paused");
        for (int i = 0; i < 3; ++i) {
            const auto start = player.nextPoll();
            CHECK(player.due(start));
            player.record({Outcome::retry, "offline"}, start, start + 10);
        }
        CHECK(player.outcome() == Outcome::stopEntity && !player.due(99999));
        CHECK(player.exhausted());
        player.retry();
        CHECK(player.due(99999) && player.failures() == 0);
        player.record(decode(player.id, 404, ""), 99999, 100000);
        player.retry();
        CHECK(!player.due(110000));
        std::cout << "HA observer checks passed\n";
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
