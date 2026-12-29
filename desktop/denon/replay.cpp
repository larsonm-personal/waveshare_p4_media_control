// Offline JSONL reader for tools/denon_info.py. No device endpoint, send
// operation or Windows receiver transport is linked into this program.
#include "denon_trace.h"
#include <denon/signal_json.h>
#include <iostream>
#include <string_view>

namespace {
nlohmann::json publicReading(const denon::Reading& reading) {
    const auto& zone = reading.zone;
    nlohmann::json result{{"on", zone.power == denon::Power::on}};
    if (zone.power == denon::Power::on) {
        result["input"] = zone.input;
        result["sound"] = zone.listeningMode;
        if (zone.volumeDb)
            result["db"] = *zone.volumeDb;
        if (zone.muted)
            result["muted"] = *zone.muted;
        if (reading.signal) {
            result["signal"] = sim::signalFields(*reading.signal);
            // The receiver can report a level the picker cannot currently offer.
            // The Auto check includes the extra DTS restriction.
            if (const auto* limit = denon::compressionBlock(reading, denon::Compression::automatic))
                result["compression_limit"] = limit;
        }
    }
    return result;
}

int replay(std::istream& source) {
    const sim::DenonReplay recording(source);
    for (const auto& frame : recording.samples()) {
        const auto reading = frame.monitor.reading(frame.at);
        nlohmann::json row{{"at_ms", frame.at}, {"read_ms", frame.readMs}};
        if (reading)
            row["denon"] = publicReading(*reading);
        else if (frame.monitor.unavailable(frame.at) == "Reading expired")
            row["denon"] = {{"stale", true}};
        else
            row["denon"] = {{"error", "Receiver unavailable"}};
        std::cout << row.dump(-1, ' ', true) << '\n';
    }
    return 0;
}
} // namespace

int main(int argc, char** argv) try {
    if (argc != 2 || std::string_view(argv[1]) != "--replay")
        return 2;
    return replay(std::cin);
} catch (const std::exception&) {
    // Never echo the input or the raw decoder error.
    return 1;
}
