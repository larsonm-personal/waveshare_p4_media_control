#include "monitor.h"
#include "large_reply.h"
#include <fstream>
#include <iostream>

#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test)) {                                                                                       \
            std::cerr << "Denon display failed at line " << __LINE__ << " " #test "\n";                      \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

int main(int argc, char** argv) {
    static dial_test::Surface::Frame frame{};
    trial::Monitor dial(frame);
    const auto& face = dial.face();
    std::ofstream frames;
    if (argc >= 2) {
        frames.open(argv[1], std::ios::binary);
        CHECK(frames.good());
    }

    // The Windows reference parses the same XML locally. The emulated P4
    // must produce these frames using EspReader and real HTTP over loopback.
    auto step = [&](const std::string& line) {
        if (line == "hold") {
            dial.begin();
        } else if (line == "zone") {
            dial.begin();
            dial.finish(denon::Reading{*denon::parseZone(sample::disc), {}});
        } else if (line == "large") {
            dial.begin();
            dial.finish(
                denon::Reading{*denon::parseZone(sample::disc), denon::parseSignal(trial::largeReply())});
        } else if (line.empty() || line == "disc" || line == "player" || line == "release" ||
                   line == "standby" || line == "lost" || line == "timeout") {
            if (!dial.pending())
                dial.begin();
            if (line == "lost" || line == "timeout")
                dial.finish({});
            else {
                const bool disc = line.empty() || line == "disc";
                const auto xml = disc ? sample::disc : line == "standby" ? sample::standby : sample::player;
                dial.finish(denon::Reading{*denon::parseZone(xml),
                                           disc ? denon::parseSignal(sample::info) : std::nullopt});
            }
        } else
            dial.input(line.c_str());
        std::cout << line << '|' << dial.state() << '\n';
        if (frames.is_open())
            frames.write(reinterpret_cast<const char*>(dial.pixels()), sizeof(frame));
    };

    step("");
    // Scripted board tests provide only the inputs they can reproduce on the panel.
    if (argc > 2) {
        for (int i = 2; i < argc; ++i)
            step(argv[i]);
        frames.close();
        CHECK(frames.good());
        return 0;
    }
    CHECK(face.source == "BD" && face.volume == "-42.5" && !face.muted);
    CHECK(face.detail == "PCM  2.0  48 kHz" && face.video == "2160p HDR10 > 1080p");
    CHECK(face.readOnly() && !face.controls.volume && !face.controls.playback && face.progress < 0);
    step("t 233 233");
    step("k 3");
    CHECK(face.volume == "-42.5" && !face.playing);
    step("hold");
    step("t 233 411");
    CHECK(face.scrolling() && dial.pending());
    step("d 233 320");
    step("d 233 220");
    step("u 233 220");
    CHECK(face.list.position() == 100 && face.settings.showAudio);
    step("k 1");
    step("t 233 411");
    CHECK(!face.scrolling() && face.source == "BD" && dial.pending());
    step("release");
    CHECK(!dial.pending() && face.source == "MPLAY" && face.volume == "-43.0" && face.muted);
    CHECK(face.detail.empty() && face.video.empty() && face.progress < 0);
    step("lost");
    CHECK(face.source == "Main zone" && face.volume == "--" && !face.muted && face.audio == "No data");
    step("disc");
    step("hold");
    step("expire");
    CHECK(dial.pending() && face.warning && face.volume == "--");
    step("release");
    CHECK(!dial.pending() && face.warning && face.detail.empty() && face.volume == "--");
    step("player");
    CHECK(!face.warning && face.muted && face.volume == "-43.0");
    step("standby");
    CHECK(face.audio == "Standby" && face.volume == "--" && face.source == "Main zone" && !face.muted);
    step("disc");
    step("hold");
    step("t 233 411");
    step("release");
    CHECK(face.scrolling() && face.list.position() == 80 && face.muted);
    step("k -1");
    step("t 233 263");
    step("t 233 411");
    step("disc");
    CHECK(!face.settings.showAudio && face.audio.empty() && face.detail.empty() && !face.video.empty());
    step("b");
    step("t 233 411");
    CHECK(face.screen == puck::Screen::awake && !face.scrolling());
    step("timeout");
    CHECK(face.audio == "No data" && face.volume == "--" && face.video.empty());
    step("disc");
    CHECK(face.volume == "-42.5" && !face.settings.showAudio);
    // Clear the previous signal first, so a cached value can't mask a failed parse.
    CHECK(trial::largeReply().size() == 32 * 1024);
    step("player");
    CHECK(face.video.empty());
    step("large");
    CHECK(face.volume == "-42.5" && face.video == "2160p HDR10 > 1080p");
    step("standby");
    CHECK(face.audio == "Standby" && face.video.empty());
    step("large");
    CHECK(face.source == "BD" && !face.muted && !face.video.empty());
    step("movie");
    CHECK(face.progress == 40 && face.time == "-66:00");
    step("wait 1000");
    CHECK(face.time == "-66:00");
    step("player");
    CHECK(face.time.empty() && face.muted);
    step("cast");
    CHECK(face.progress == 45 && face.time == "-1:28" && face.mediaFormat == "Cast  avc1, mp4a");
    step("wait 1000");
    CHECK(face.time == "-1:27");
    step("paused");
    step("wait 1500");
    CHECK(!face.playing && face.time == "-1:28");
    step("live");
    CHECK(face.progress < 0 && face.time.empty() && face.audio == "Playing  /  Live");
    step("inactive");
    CHECK(face.mediaFormat.empty() && face.muted && !face.playing);
    if (frames.is_open()) {
        frames.close();
        CHECK(frames.good());
    }
}
