#include "codec_rule.h"
#include "scene_run.h"
#include <algorithm>

namespace sim {
namespace {
// Keep punctuation (notably the plus in DD+) and ignore display padding.
std::string codecName(const std::string& text) {
    std::string name;
    bool space = false;
    for (char c : text) {
        if (c == ' ') {
            space = !name.empty();
            continue;
        }
        if (space)
            name += ' ';
        space = false;
        name += c >= 'a' && c <= 'z' ? static_cast<char>(c - 'a' + 'A') : c;
    }
    return name;
}
} // namespace

CodecChoice chooseCodec(const CodecRule& rule, const av::State& seen, const denon::Reading& receiver,
                        av::Millis selectedAt, av::Millis now) {
    const auto since = std::max({selectedAt, seen.receiver.since(), seen.input.since()});
    if (!currentAudioSource(seen, receiver, now) || seen.input.predates(selectedAt) ||
        seen.codec.predates(since) || !receiver.signal)
        return {};
    const auto observed = seen.codec.at(now);
    if (observed.empty() || observed != receiver.signal->codec)
        return {};
    const auto name = codecName(observed);
    if (name.empty())
        return {};
    const bool matches = name == codecName(rule.equals);
    return {observed, matches, matches ? rule.thenLevel : rule.elseLevel};
}

std::string CodecChoice::describe(const CodecRule& rule) const {
    if (!matches)
        return rule.unknown == UnknownCodec::skip ? "unknown -> skip" : "unknown -> fail";
    std::string result = *matches ? "then" : "else";
    return result + (level ? std::string(" -> compression ") + denon::name(*level) : " -> no change");
}

void insertCompression(std::vector<AudioTarget>& audio, denon::Compression level) {
    // Match the normal settings order. Mode and loudness affect DRC availability.
    const auto after = std::find_if(audio.begin(), audio.end(), [](const auto& item) {
        return std::holds_alternative<denon::SetDynamicEq>(item.value) ||
               std::holds_alternative<denon::DynamicVolume>(item.value);
    });
    audio.insert(after, AudioTarget{"Compression", level});
}
} // namespace sim
