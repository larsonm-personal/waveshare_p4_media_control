// Machine-readable companion for the PC room. Use the same identity check,
// main-zone reads and source-change checks as the native monitor.
#include <denon/windows.h>
#include <volume.h>
#include <algorithm>
#include <cmath>
#include "denon_trace.h"
#include <denon/signal_json.h>
#include <iostream>
#include <charconv>
#include <utility>

namespace {
// The live room and replays both suppress retained settings in standby.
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

// Offline conversion only. The room supplies completed polls, never a receiver address.
int record(std::istream& source) {
    sim::DenonTraceEncoder encoder;
    const auto samples = nlohmann::json::parse(source);
    puck::Millis previous = 0;
    for (const auto& sample : samples) {
        const auto start = sample.at("start_ms").get<puck::Millis>();
        const auto end = sample.at("at_ms").get<puck::Millis>();
        if (start < previous || end < start)
            return 2;
        std::cout << encoder.line(sim::readDenon(sample), start, end, /*combined=*/true) << '\n';
        previous = end;
    }
    return 0;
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

int printInputs(const denon::WindowsReceiver& receiver, unsigned short menuPort) {
    auto inputs = nlohmann::json::array();
    for (const auto& item : receiver.readInputs(menuPort)) {
        nlohmann::json row{{"source", item.source}, {"label", item.label}};
        // Match the scene compiler's canonical names, never the editable label.
        if (const auto input = denon::inputFromName(item.source))
            row["input"] = denon::name(*input);
        if (item.visible)
            row["visible"] = *item.visible;
        if (item.hdmiPort)
            row["hdmi_port"] = *item.hdmiPort;
        inputs.push_back(std::move(row));
    }
    std::cout << inputs.dump(-1, ' ', true) << '\n';
    return 0;
}

// One command per transaction. Only absolute goals can request a retry from the P4.
// A menu press uses the same model and main-zone check without a decoder query.
const char* control(denon::WindowsReceiver& receiver, const denon::Zone& shown,
                    const nlohmann::json& request) {
    const auto key = request.at("key").get<std::string>();
    const auto value = request.at(key == "input" ? "input" : "value").get<std::string>();
    auto command = key == "menu" ? denon::parseMenuKey(value) : denon::parseSetting(key, value);
    if (key == "power" && (value == "on" || value == "off"))
        command = value == "on" ? denon::Power::on : denon::Power::standby;
    if (!command)
        return "blocked";

    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(3);
    if (denon::needsSignal(*command)) {
        const auto current = receiver.readFor(*command);
        const auto& signal = request.at("shown").at("signal");
        if (!denon::sameControlState(shown, current.zone) || !current.signal ||
            signal.at("codec") != current.signal->codec)
            return "blocked";
        const auto same = denon::matches(current, *command);
        if (!same)
            return "blocked";
        if (*same)
            return "unchanged";
        auto field = key;
        std::replace(field.begin(), field.end(), '-', '_');
        if (signal.at(field) != sim::signalFields(*current.signal).at(field))
            return "blocked";
    }
    const auto outcome = receiver.sendIfUnchanged(*command, shown, deadline);
    if (outcome == denon::SendResult::uncertain)
        return "uncertain";
    return outcome == denon::SendResult::acknowledged ? "sent" : "blocked";
}

// The P4 has already bounded the gesture and chosen an absolute target.
// Confirm over the same client before doing any optional format queries.
int level(denon::WindowsReceiver& receiver, const denon::Zone& shown, const nlohmann::json& request) {
    const auto& key = request.at("key");
    nlohmann::json reply{{"level_result", "checked"}};
    if (key != "level_read") {
        const auto ceiling = request.at("ceiling_db").get<double>();
        if (ceiling > 0 || ceiling <= -80)
            return 2;
        denon::Command command;
        if (key == "volume") {
            const auto db = request.at("db").get<double>();
            if (db > ceiling || db == *shown.volumeDb ||
                std::abs(db - *shown.volumeDb) > volume::Dial::maxChangeDb)
                return 2;
            command = denon::SetVolume{db};
        } else {
            const auto muted = request.at("muted").get<bool>();
            if (muted == *shown.muted || (!muted && *shown.volumeDb > ceiling))
                return 2;
            command = denon::SetMute{muted};
        }
        const auto deadline =
            std::chrono::steady_clock::now() + std::chrono::milliseconds(volume::Dial::timeoutMs);
        const auto sent = receiver.sendIfUnchanged(command, shown, deadline);
        reply["level_result"] = sent == denon::SendResult::acknowledged ? "sent"
                                : sent == denon::SendResult::uncertain  ? "uncertain"
                                                                        : "blocked";
    }
    try {
        reply["zone"] = publicReading({receiver.readZone(), {}});
    } catch (const std::runtime_error&) {
        // Keep the delivery status even if immediate readback failed.
    }
    std::cout << reply.dump(-1, ' ', true) << '\n';
    return 0;
}

// A click acts on the main zone the user saw. Never retry a relative gesture.
int apply(denon::WindowsReceiver& receiver) {
    nlohmann::json request;
    std::cin >> request;
    const auto& shown = request.at("shown");
    const auto& key = request.at("key");
    denon::Zone zone;
    if (shown.at("on").get<bool>()) {
        zone = {denon::Power::on, shown.at("input").get<std::string>(), shown.at("db").get<double>(),
                shown.at("muted").get<bool>(), shown.at("sound").get<std::string>()};
    } else if (key != "power" || request.at("value") != "on") {
        return 2;
    }
    if (key == "volume" || key == "mute" || key == "level_read")
        return level(receiver, zone, request);
    const nlohmann::json result{{"delivery", control(receiver, zone, request)}};
    std::cout << result.dump() << '\n';
    return 0;
}
} // namespace

int main(int argc, char** argv) try {
    if (argc == 2 && std::string_view(argv[1]) == "--record")
        return record(std::cin);
    if (argc == 2 && std::string_view(argv[1]) == "--replay")
        return replay(std::cin);
    if (argc != 3 && argc != 4)
        return 2;
    std::string host = argv[1];
    unsigned short port = 8080;
    unsigned short menuPort = denon::webControlPort;
    // The loopback receiver uses a free port. Room addresses stay on Denon's port.
    constexpr std::string_view loopback = "127.0.0.1:";
    if (host.compare(0, loopback.size(), loopback) == 0) {
        const auto end = host.data() + host.size();
        const auto parsed = std::from_chars(host.data() + loopback.size(), end, port);
        if (parsed.ec != std::errc{} || parsed.ptr != end || !port)
            return 2;
        host = "127.0.0.1";
        menuPort = port;
    }
    denon::WindowsReceiver receiver(host, argv[2], port);
    if (argc == 4 && std::string_view(argv[3]) == "--inputs")
        return printInputs(receiver, menuPort);
    const bool zoneOnly = argc == 4 && std::string_view(argv[3]) == "--zone";
    if (argc == 4 && !zoneOnly)
        return std::string_view(argv[3]) == "--apply" ? apply(receiver) : 2;
    auto result = publicReading(zoneOnly ? denon::Reading{receiver.readZone(), {}} : receiver.read());
    result["model"] = argv[2];
    std::cout << result.dump() << '\n';
    return 0;
} catch (const std::exception&) {
    // The room monitor can retry without exposing the raw HTTP response.
    return 1;
}
