#include "codec_rule.h"
#include "scene_run.h"
#include <algorithm>
#include <puck_abi.h>

namespace sim {
CodecChoice codecChoice(const CodecRule& rule, uint32_t branch, const std::string& codec) {
    if (branch != PK_BRANCH_THEN && branch != PK_BRANCH_ELSE)
        return {};
    const bool matches = branch == PK_BRANCH_THEN;
    return {codec, matches, matches ? rule.thenLevel : rule.elseLevel};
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
