#include <denon/windows.h>
#include <iostream>
#include <stdexcept>
#include <string_view>

int main(int argc, char** argv) {
    const bool zoneOnly = argc > 1 && std::string_view(argv[1]) == "--zone";
    if (zoneOnly) {
        ++argv;
        --argc;
    }
    if (argc < 2 || argc > 4) {
        std::cerr << "Usage: denon_read [--zone] HOST [MODEL [PORT]]\n";
        return 2;
    }
    try {
        const int port = argc == 4 ? std::stoi(argv[3]) : 8080;
        if (port < 1 || port > 65535)
            throw std::invalid_argument("Invalid port");
        denon::WindowsReceiver reader(argv[1], argc >= 3 ? argv[2] : "AVR-X3900H",
                                      static_cast<unsigned short>(port));
        const auto reading = zoneOnly ? denon::Reading{reader.readZone(), {}} : reader.read();
        const auto& zone = reading.zone;
        const bool on = zone.power == denon::Power::on;
        std::cout << "Main zone " << (on ? "on" : "standby") << '\n';
        if (!on)
            std::cout << "Last reported settings (not active)\n";
        if (!zone.input.empty())
            std::cout << "Input " << zone.input << '\n';
        if (zone.volumeDb)
            std::cout << "Volume " << *zone.volumeDb << " dB\n";
        if (zone.muted)
            std::cout << "Mute " << (*zone.muted ? "on" : "off") << '\n';
        if (!zone.listeningMode.empty())
            std::cout << "Mode " << zone.listeningMode << '\n';
        if (reading.signal) {
            auto& s = *reading.signal;
            if (s.compression)
                std::cout << "Compression " << denon::name(*s.compression) << '\n';
            if (s.dynamicVolume)
                std::cout << "Dynamic Volume " << denon::name(*s.dynamicVolume) << '\n';
            if (s.loudness)
                std::cout << "Loudness Management " << (*s.loudness ? "on" : "off") << '\n';
            if (s.dynamicEq)
                std::cout << "Dynamic EQ " << (*s.dynamicEq ? "on" : "off") << '\n';
            if (!s.codec.empty())
                std::cout << "Signal " << s.codec << '\n';
            if (!s.channels.empty()) {
                std::cout << "Input channels";
                for (const auto& channel : s.channels)
                    std::cout << " " << channel;
                std::cout << '\n';
            }
            if (!s.sampleRate.empty())
                std::cout << "Rate " << s.sampleRate << '\n';
            if (!s.hdmiIn.empty())
                std::cout << "HDMI in " << s.hdmiIn << '\n';
            if (!s.hdmiOut.empty())
                std::cout << "HDMI out " << s.hdmiOut << '\n';
            if (!s.hdrIn.empty())
                std::cout << "Range in " << s.hdrIn << '\n';
            if (!s.hdrOut.empty())
                std::cout << "Range out " << s.hdrOut << '\n';
        }
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
