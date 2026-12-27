#include "volume.h"
#include <climits>
#include <cstdio>
#include <cstdlib>
#include <limits>

#define CHECK(c)                                                                                             \
    do {                                                                                                     \
        if (!(c)) {                                                                                          \
            std::printf("Volume check failed at line %d: %s\n", __LINE__, #c);                               \
            std::abort();                                                                                    \
        }                                                                                                    \
    } while (false)

namespace {
using namespace volume;
constexpr Limits bounds{-80, -30};

double volumeCommand(Dial& dial, Millis at) {
    auto cmd = dial.next(at);
    CHECK(cmd && std::holds_alternative<SetVolume>(*cmd));
    return std::get<SetVolume>(*cmd).db;
}

bool muteCommand(Dial& dial, Millis at) {
    auto cmd = dial.next(at);
    CHECK(cmd && std::holds_alternative<SetMute>(*cmd));
    return std::get<SetMute>(*cmd).muted;
}

void batching() {
    Dial completed(bounds);
    completed.observe({-32, false}, 0, 0);
    CHECK(completed.turn(6, 1));
    const auto batch = completed.next(1, Batch::complete);
    CHECK(batch && std::get<SetVolume>(*batch).db == -30);
    CHECK(!completed.next(2, Batch::complete)); // Already waiting for readback.

    Dial dial(bounds);
    CHECK(!dial.turn(1, 0));
    dial.observe({-45, false}, 0, 0);
    CHECK(dial.turn(-1, 1));
    CHECK(!dial.next(75));
    CHECK(volumeCommand(dial, 76) == -45.5);
    CHECK(dial.confirmed()->db == -45 && dial.waiting());
    CHECK(dial.turn(3, 80));
    CHECK(dial.turn(-1, 89));
    CHECK(dial.target()->db == -44.5);
    dial.observe({-45.5, false}, 42, 90); // An earlier read carrying the right number.
    CHECK(dial.waiting());
    dial.observe({-45, false}, 100, 110);
    CHECK(!dial.next(250));
    dial.observe({-45.5, false}, 251, 265);
    CHECK(volumeCommand(dial, 265) == -44.5);
    dial.observe({-44.5, false}, 300, 305);
    CHECK(!dial.waiting() && !dial.next(305));
    CHECK(dial.turn(-4, 310) && dial.turn(4, 320));
    CHECK(!dial.next(500)); // Reversal cancelled the batch.
}

void limitsAndMute() {
    Dial dial(bounds);
    dial.observe({-31, false}, 0, 0);
    CHECK(dial.turn(INT_MAX, 1));
    CHECK(volumeCommand(dial, 76) == -30);
    dial.observe({-30, false}, 80, 80);
    CHECK(!dial.turn(1, 90));
    CHECK(dial.turn(INT_MIN, 91));
    CHECK(dial.setMuted(true, 92) && muteCommand(dial, 92));
    dial.observe({-30, true}, 100, 100);
    CHECK(dial.setMuted(false, 101));
    CHECK(!dial.next(110));
    CHECK(volumeCommand(dial, 166) == -33);
    dial.observe({-33, true}, 200, 210);
    CHECK(!muteCommand(dial, 210));
    dial.observe({-33, false}, 300, 310);
    CHECK(!dial.setMuted(false, 311));
    dial.observe({-79.5, false}, 320, 320);
    CHECK(dial.turn(-8, 321) && volumeCommand(dial, 400) == -80);
    dial.observe({-13, true}, 410, 410);
    CHECK(!dial.setMuted(false, 420) && !dial.turn(1, 430));
    CHECK(!dial.next(600));
    Dial custom({-80, -30, 1.5});
    custom.observe({-42, false}, 0, 0);
    CHECK(custom.turn(1, 1) && volumeCommand(custom, 100) == -40.5);
}

void lostAndExternal() {
    Dial dial(bounds);
    dial.observe({-50, false}, 0, 0);
    CHECK(dial.turn(3, 10));
    CHECK(volumeCommand(dial, 100) == -48.5);
    CHECK(dial.turn(5, 105));
    dial.observe({-61, false}, 200, 202);
    CHECK(!dial.waiting() && dial.target()->db == -61 && !dial.next(210));
    dial.observe({-48.5, false}, 190, 220);
    CHECK(dial.confirmed()->db == -61);
    CHECK(dial.turn(1, 240));
    CHECK(volumeCommand(dial, 315) == -60.5);
    CHECK(dial.turn(4, 320) && dial.setMuted(true, 330));
    CHECK(!dial.next(1515) && !dial.confirmed() && !dial.target());
    dial.observe({-60.5, false}, 400, 1516);
    CHECK(!dial.confirmed() && !dial.turn(2, 1517));
    dial.observe({-60.5, false}, 1600, 1601);
    CHECK(!dial.next(2000) && !dial.waiting());
    CHECK(dial.turn(1, 2010));
    dial.reset(2020);
    dial.observe({-60.5, false}, 2011, 2021);
    CHECK(!dial.confirmed());
    dial.observe({-50, false}, 2100, 2100);
    CHECK(!dial.next(2200));
    CHECK(!dial.turn(1, 5100) && !dial.confirmed());
    dial.observe({-40, false}, 5400, 5300); // future
    CHECK(!dial.confirmed());
    dial.observe({-40, false}, 5301, 5302);
    CHECK(dial.turn(1, 5303));
    dial.observe({-55, false}, 5320, 5320); // remote during batching
    CHECK(!dial.next(5450) && dial.target()->db == -55);
    dial.observe({-57, true}, 9000, 9000); // First fresh idle reading after a long gap.
    CHECK(dial.confirmed() && dial.confirmed()->db == -57 && !dial.pending());
    CHECK(dial.turn(1, 9010) && dial.pending());
    dial.observe({-57, true}, 12050, 12050); // A stale batch cannot use the new sample.
    CHECK(!dial.confirmed() && !dial.pending() && !dial.next(12050));
}

void firstTurn() {
    Dial dial(bounds);
    CHECK(!dial.wakeTurn(1, 0)); // No powered session.
    dial.observe({-45, false}, 1, 1);
    CHECK(dial.wakeTurn(-1, 60000));
    CHECK(!dial.confirmed() && !dial.target() && dial.refreshing());
    dial.observe({-45, false}, 59990, 60040); // Old read arrived after wake.
    CHECK(!dial.next(60100) && !dial.setMuted(true, 60101));
    dial.observe({-50, true}, 60010, 60300);
    CHECK(volumeCommand(dial, 60300) == -50.5);
    CHECK(!dial.refreshing() && !dial.next(60301) && !dial.wakeTurn(1, 60302));
    dial.observe({-50.5, true}, 60310, 60410);
    CHECK(!dial.next(60411) && dial.confirmed()->muted);

    CHECK(dial.wakeTurn(1, 61000));
    CHECK(dial.turn(-1, 61010));
    dial.observe({-42, false}, 61020, 61100);
    CHECK(!dial.next(61101) && dial.target()->db == -42);
    CHECK(dial.wakeTurn(INT_MAX, 62000) && dial.wakeDeltaDb() == Dial::maxChangeDb);
    dial.observe({-31, false}, 62001, 62002);
    CHECK(!dial.next(62074) && volumeCommand(dial, 62075) == -30);

    dial.reset(63000);
    dial.observe({-45, false}, 63001, 63002);
    CHECK(dial.wakeTurn(1, 64000));
    CHECK(dial.turn(1, 65199));
    CHECK(!dial.next(65200) && !dial.refreshing()); // More motion cannot extend the deadline.
    dial.observe({-40, false}, 64100, 65300);
    CHECK(!dial.confirmed());
    dial.observe({-40, false}, 65301, 65302);
    CHECK(!dial.next(65400));
    CHECK(dial.wakeTurn(1, 66000));
    dial.reset(66001); // A different route cannot inherit the turn.
    dial.observe({-55, false}, 66002, 66003);
    CHECK(!dial.next(66200));
    CHECK(dial.wakeTurn(1, 67000));
    dial.observe({-45, false}, 67001, 68200); // Deadline elapsed without a timer tick.
    CHECK(!dial.refreshing() && !dial.next(68200));
}

void invalid() {
    auto nan = std::numeric_limits<double>::quiet_NaN();
    for (auto limits :
         {Limits{-80, {}}, Limits{-80, nan}, Limits{-80, -81}, Limits{-80, -30, 0}, Limits{-80, -30, 0.25}}) {
        Dial dial(limits);
        dial.observe({-44, false}, 0, 0);
        CHECK(!dial.enabled() && !dial.turn(-1, 1) && !dial.setMuted(true, 2) && !dial.next(100));
    }
    for (double db : {nan, -81.0, -43.8}) {
        Dial dial(bounds);
        dial.observe({db, false}, 0, 0);
        CHECK(!dial.confirmed() && !dial.turn(1, 1));
    }
}
} // namespace

#ifdef ESP_PLATFORM
extern "C" void app_main() {
#else
int main() {
#endif
    batching();
    limitsAndMute();
    lostAndExternal();
    firstTurn();
    invalid();
    std::puts("Volume checks passed");
}
