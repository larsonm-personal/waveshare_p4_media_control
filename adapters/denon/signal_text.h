#pragma once
#include <denon/avr.h>
#include <algorithm>

namespace puck {
// Only conventional input positions can be summarized as a bed and LFE.
// Webmin keeps the receiver's exact labels, including unfamiliar positions.
inline std::string channelLayout(const std::vector<std::string>& channels) {
    constexpr std::string_view bed[] = {"FL", "C", "FR", "SL", "SR", "SB", "SBL", "SBR"};
    unsigned count = 0;
    bool lfe = false;
    for (const auto& channel : channels) {
        if (channel == "LFE")
            lfe = true;
        else if (std::find(std::begin(bed), std::end(bed), channel) != std::end(bed))
            ++count;
        else
            return {};
    }
    return count ? std::to_string(count) + (lfe ? ".1" : ".0") : "";
}

inline std::string audioSignal(const denon::Signal& signal) {
    auto text = signal.codec;
    if (text.empty())
        return {};
    const auto layout = channelLayout(signal.channels);
    if (!layout.empty())
        text += "  " + layout;
    if (!signal.sampleRate.empty())
        text += "  " + signal.sampleRate;
    return text;
}

inline std::string hdmiSignal(const std::string& resolution, const std::string& range) {
    if (resolution.empty())
        return range;
    return range.empty() ? resolution : resolution + " " + range;
}
} // namespace puck
