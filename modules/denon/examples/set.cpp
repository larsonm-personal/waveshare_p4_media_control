#include <denon/windows.h>
#include <chrono>
#include <iostream>
#include <stdexcept>
#include <thread>

int main(int argc, char** argv) {
    if (argc != 4 && argc != 5) {
        std::cerr << "Usage: denon_set HOST SETTING VALUE [PORT]\n"
                  << "  input           BD | MPLAY | SAT/CBL | BT | TV | NET | GAME | AUX1 | AUX2 | CD | "
                     "PHONO | TUNER\n"
                  << "  compression     off | low | medium | high | auto\n"
                  << "  dynamic-volume  off | light | medium | heavy\n"
                  << "  mode            auto | stereo | direct | \"pure direct\"\n"
                  << "  loudness        on | off\n"
                  << "  dynamic-eq      on | off\n";
        return 2;
    }
    try {
        const auto command = denon::parseSetting(argv[2], argv[3]);
        if (!command)
            throw std::invalid_argument("Unknown setting or value. Run denon_set for usage.");
        const int port = argc == 5 ? std::stoi(argv[4]) : 8080;
        if (port < 1 || port > 65535)
            throw std::invalid_argument("Invalid port");
        denon::WindowsReceiver receiver(argv[1], "AVR-X3900H", static_cast<unsigned short>(port));
        auto before = receiver.readFor(*command);
        if (before.zone.power != denon::Power::on)
            throw std::runtime_error("Main zone is in standby.");
        auto same = matches(before, *command);
        if (!same)
            throw std::runtime_error("Setting unavailable for this signal or mode.");
        if (*same) {
            std::cout << "Already set\n";
            return 0;
        }
        receiver.send(*command, &before.zone);
        for (int i = 0; i < 4; ++i) {
            std::this_thread::sleep_for(std::chrono::milliseconds(250));
            const auto after = receiver.readFor(*command);
            // Mode changes must stay on the original input. Input selection
            // is confirmed by checking the destination in matches() below.
            if ((denon::needsSignal(*command) && !denon::sameSignalSource(before.zone, after.zone)) ||
                (std::holds_alternative<denon::SoundMode>(*command) && before.zone.input != after.zone.input))
                throw std::runtime_error("Denon source changed after sending. Setting unconfirmed.");
            if (std::holds_alternative<denon::Compression>(*command) && after.signal &&
                after.signal->codec != before.signal->codec)
                throw std::runtime_error("Denon codec changed after sending. Compression unconfirmed.");
            if (matches(after, *command).value_or(false)) {
                std::cout << "Confirmed " << argv[2] << " " << argv[3] << '\n';
                return 0;
            }
        }
        throw std::runtime_error("Sent once. The receiver did not confirm this setting.");
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
