#pragma once
#include <denon/avr.h>
#include <cstdint>
#include <vector>
#include <optional>
#include <string>

namespace sim {
// Only an optional receiver compression change can be conditional.
enum class UnknownCodec { skip, fail };
struct CodecRule {
    std::string equals;
    std::optional<denon::Compression> thenLevel, elseLevel;
    UnknownCodec unknown = UnknownCodec::fail;
};

struct AudioTarget;
// Native labels and typed compression levels for the selected Rust branch.
struct CodecChoice {
    std::string observed;
    std::optional<bool> matches;
    std::optional<denon::Compression> level;
    std::string describe(const CodecRule& rule) const;
};
CodecChoice codecChoice(const CodecRule& rule, uint32_t branch, const std::string& codec);
void insertCompression(std::vector<AudioTarget>& audio, denon::Compression level);
} // namespace sim
