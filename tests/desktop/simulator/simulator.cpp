#include "config/config_store.h"
#include "simulator_checks.h"
#include "simulator/room.h"
#include <array>
#include <fstream>
#include <iostream>

namespace desktop_tests {
using namespace sim;
static bool saveFrames = false;

void capture(Display& display, const Dashboard& frame, const char* name) {
    display.hover(0, 0);
    const auto* pixels = display.render(frame);
    CHECK((pixels[cy * width + cx] & 0xffffff) != 0);
    if (!saveFrames)
        return;

    std::ofstream file(std::string(PUCK_CAPTURE_DIR) + "/" + name + ".ppm", std::ios::binary);
    file << "P6\n" << width << ' ' << height << "\n255\n";
    std::array<char, 3 * width> row;
    for (int y = 0; y < height; ++y) {
        for (int x = 0; x < width; ++x) {
            const auto pixel = pixels[y * width + x];
            row[3 * x] = static_cast<char>(pixel >> 16);
            row[3 * x + 1] = static_cast<char>(pixel >> 8);
            row[3 * x + 2] = static_cast<char>(pixel);
        }
        file.write(row.data(), row.size());
    }
    file.close();
    CHECK(file.good());
}

void run(int argc, char** argv) {
    if (argc && std::string_view(argv[0]) == "--capture") {
        saveFrames = true;
        --argc;
        ++argv;
    }
    const std::string_view option = argc ? argv[0] : "";
    if (argc == 1 && runPlayerSamples(option))
        return;
#ifdef _WIN32
    if (argc == 1 && option.find_first_not_of("0123456789") == std::string_view::npos)
        return checkHaServer(argv[0]);
#endif
    if (argc && (argc != 2 || (option != "--ir-catalog" && option != "--ir-picker")))
        throw std::invalid_argument("Usage: puck_tests [--capture] [--ir-catalog FILE | --ir-picker INDEX]");
#ifndef PUCK_BEAMHOUND
    if (option == "--ir-picker")
        throw std::invalid_argument("This build has no guided picker.");
#endif

    const auto example = Json::parse(std::ifstream("config.example.json"));
    const auto cfg = parseConfig(example);
    Display display;
    checkScenes(display, cfg, example);
    checkPages(display, cfg, example);
    checkIr(display, cfg, option, argc == 2 ? argv[1] : nullptr);
    checkDenon(display, cfg);
    checkObserver(display);
    checkPlayers(display);
    checkHid(display);

    Room room(cfg);
    capture(display, room.snapshot(0), "playing");
    room.press(Key::scenes, 1);
    capture(display, room.snapshot(1), "scenes");
}
} // namespace desktop_tests

int main(int argc, char** argv) {
    try {
        desktop_tests::run(argc - 1, argv + 1);
        std::cout << desktop_tests::checks << " checks passed\n";
    } catch (const std::exception& e) {
        std::cerr << "Failed: " << e.what() << '\n';
        return 1;
    }
}
