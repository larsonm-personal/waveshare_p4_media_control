#include "volume.h"
#include <climits>
#include <iostream>
#include <limits>
#include <stdexcept>
#include <string>

#define CHECK(c) do { if (!(c)) throw std::runtime_error(std::string("line ") + std::to_string(__LINE__) + " " #c); } while(false)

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
    Dial dial(bounds);
    CHECK(!dial.turn(1,0));
    dial.observe({-45,false},0,0);
    CHECK(dial.turn(-1,1));
    CHECK(!dial.next(75));
    CHECK(volumeCommand(dial,76) == -45.5);
    CHECK(dial.confirmed()->db == -45 && dial.waiting());
    CHECK(dial.turn(3,80));
    CHECK(dial.turn(-1,89));
    CHECK(dial.target()->db == -44.5);
    dial.observe({-45.5,false},42,90); // An earlier read carrying the right number.
    CHECK(dial.waiting());
    dial.observe({-45,false},100,110);
    CHECK(!dial.next(250));
    dial.observe({-45.5,false},251,265);
    CHECK(volumeCommand(dial,265) == -44.5);
    dial.observe({-44.5,false},300,305);
    CHECK(!dial.waiting() && !dial.next(305));
    CHECK(dial.turn(-4,310) && dial.turn(4,320));
    CHECK(!dial.next(500)); // Reversal cancelled the batch.
}

void limitsAndMute() {
    Dial dial(bounds);
    dial.observe({-31,false},0,0);
    CHECK(dial.turn(INT_MAX,1));
    CHECK(volumeCommand(dial,76) == -30);
    dial.observe({-30,false},80,80);
    CHECK(!dial.turn(1,90));
    CHECK(dial.turn(INT_MIN,91));
    CHECK(dial.setMuted(true,92) && muteCommand(dial,92));
    dial.observe({-30,true},100,100);
    CHECK(dial.setMuted(false,101));
    CHECK(!dial.next(110));
    CHECK(volumeCommand(dial,166) == -33);
    dial.observe({-33,true},200,210);
    CHECK(!muteCommand(dial,210));
    dial.observe({-33,false},300,310);
    CHECK(!dial.setMuted(false,311));
    dial.observe({-79.5,false},320,320);
    CHECK(dial.turn(-8,321) && volumeCommand(dial,400) == -80);
    dial.observe({-13,true},410,410);
    CHECK(!dial.setMuted(false,420) && !dial.turn(1,430));
    CHECK(!dial.next(600));
    Dial custom({-80,-30,1.5});
    custom.observe({-42,false},0,0);
    CHECK(custom.turn(1,1) && volumeCommand(custom,100) == -40.5);
}

void lostAndExternal() {
    Dial dial(bounds);
    dial.observe({-50,false},0,0);
    CHECK(dial.turn(3,10));
    CHECK(volumeCommand(dial,100) == -48.5);
    CHECK(dial.turn(5,105));
    dial.observe({-61,false},200,202);
    CHECK(!dial.waiting() && dial.target()->db == -61 && !dial.next(210));
    dial.observe({-48.5,false},190,220);
    CHECK(dial.confirmed()->db == -61);
    CHECK(dial.turn(1,240));
    CHECK(volumeCommand(dial,315) == -60.5);
    CHECK(dial.turn(4,320) && dial.setMuted(true,330));
    CHECK(!dial.next(1515) && !dial.confirmed() && !dial.target());
    dial.observe({-60.5,false},400,1516);
    CHECK(!dial.confirmed() && !dial.turn(2,1517));
    dial.observe({-60.5,false},1600,1601);
    CHECK(!dial.next(2000) && !dial.waiting());
    CHECK(dial.turn(1,2010));
    dial.reset(2020);
    dial.observe({-60.5,false},2011,2021);
    CHECK(!dial.confirmed());
    dial.observe({-50,false},2100,2100);
    CHECK(!dial.next(2200));
    CHECK(!dial.turn(1,5100) && !dial.confirmed());
    dial.observe({-40,false},5400,5300); // future
    CHECK(!dial.confirmed());
    dial.observe({-40,false},5301,5302);
    CHECK(dial.turn(1,5303));
    dial.observe({-55,false},5320,5320); // remote during batching
    CHECK(!dial.next(5450) && dial.target()->db == -55);
}

void invalid() {
    auto nan = std::numeric_limits<double>::quiet_NaN();
    for (auto limits : {Limits{-80,{}}, Limits{-80,nan}, Limits{-80,-81},
                        Limits{-80,-30,0}, Limits{-80,-30,0.25}}) {
        Dial dial(limits);
        dial.observe({-44,false},0,0);
        CHECK(!dial.enabled() && !dial.turn(-1,1) && !dial.setMuted(true,2) && !dial.next(100));
    }
    for (double db : {nan, -81.0, -43.8}) {
        Dial dial(bounds);
        dial.observe({db,false},0,0);
        CHECK(!dial.confirmed() && !dial.turn(1,1));
    }
}
} // namespace

int main() {
    try {
        batching();
        limitsAndMute();
        lostAndExternal();
        invalid();
        std::cout << "Volume checks passed\n";
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
