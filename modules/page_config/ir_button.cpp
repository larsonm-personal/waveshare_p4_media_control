#include "ir_button.h"
#include <algorithm>
#include <cstdlib>
#include <stdexcept>
#include <utility>
#include <nlohmann/json.hpp>

namespace ir_button {
namespace {
using Json = nlohmann::json;

bool text(const Json& field, size_t limit) {
    if (!field.is_string())
        return false;
    const auto& s = field.get_ref<const std::string&>();
    return s.size() <= limit && s.find_first_not_of(' ') != std::string::npos &&
           std::none_of(s.begin(), s.end(), [](unsigned char c) { return c < 32 || c == 127; });
}

// Mirror closet_ir/waveform.py checked_signal, including the optional trailing idle gap.
Signal readSignal(const Json& obj, const std::string& path) {
    const auto& hz = obj.at("carrier_hz");
    const auto& timings = obj.at("timings_us");
    if (!hz.is_number_integer() || hz < 20000 || hz > 60000 || !timings.is_array() || timings.size() < 3 ||
        timings.size() > 7168)
        throw std::runtime_error("Invalid carrier or timing count at " + path);
    Signal signal{hz.get<int>(), {}};
    int duration = 0;
    for (size_t i = 0; i < timings.size(); ++i) {
        const auto& t = timings[i];
        const bool mark = i % 2 == 0;
        if (!t.is_number_integer() || (t.is_number_unsigned() && t.get<uint64_t>() > 100000) || t < -100000 ||
            t > 100000 || (mark ? t <= 0 : t >= 0))
            throw std::runtime_error("Expected alternating IR marks and spaces at " + path);
        if (!mark && i + 1 == timings.size())
            break;
        signal.timingsUs.push_back(t.get<int>());
        duration += std::abs(signal.timingsUs.back());
    }
    if (duration > 1000000)
        throw std::runtime_error("IR frame exceeds one second at " + path);
    return signal;
}
} // namespace

bool embedsSignal(const Json& action) {
    return action.contains("ir") && action.at("ir").contains("timings_us");
}

Button read(const Json& value, const std::string& path) {
    if (!value.is_object() || value.size() != 2 || !value.contains("label") || !text(value.at("label"), 64) ||
        !value.contains("ir") || !value.at("ir").is_object())
        throw std::runtime_error("Expected a label and an IR source at " + path);
    const auto& ir = value.at("ir");
    const auto label = value.at("label").get<std::string>();
    if (ir.size() == 2 && ir.contains("carrier_hz") && ir.contains("timings_us"))
        return {label, readSignal(ir, path + ".ir")};
    if (ir.size() == 4 && ir.contains("database") && ir.at("database") == "OpenInfrared" &&
        ir.contains("profile") && text(ir.at("profile"), 512) && ir.contains("button") &&
        text(ir.at("button"), 256) && ir.contains("revision") && ir.at("revision").is_string()) {
        const auto& rev = ir.at("revision").get_ref<const std::string&>();
        if (rev.size() == 40 && rev.find_first_not_of("0123456789abcdef") == std::string::npos)
            return {label, CatalogKey{rev, ir.at("profile"), ir.at("button")}};
    }
    throw std::runtime_error("Expected one OpenInfrared reference or one embedded frame at " + path + ".ir");
}

Json write(const Button& button) {
    Json ir;
    if (const auto key = std::get_if<CatalogKey>(&button.source)) {
        ir = {{"database", "OpenInfrared"},
              {"revision", key->revision},
              {"profile", key->profile},
              {"button", key->button}};
    } else {
        const auto& signal = std::get<Signal>(button.source);
        ir = {{"carrier_hz", signal.carrierHz}, {"timings_us", signal.timingsUs}};
    }
    return {{"label", button.label}, {"ir", std::move(ir)}};
}
} // namespace ir_button
