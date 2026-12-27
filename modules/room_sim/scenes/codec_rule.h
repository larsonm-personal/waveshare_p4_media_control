#pragma once
#include <denon/avr.h>
#include <sequence.h>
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
// Read a codec only from diagnostics taken after selection on this input.
struct CodecChoice {
    std::string observed;
    std::optional<bool> matches;
    std::optional<denon::Compression> level;
    std::string describe(const CodecRule& rule) const;
};
CodecChoice chooseCodec(const CodecRule& rule, const av::State& seen, const denon::Reading& receiver,
                        av::Millis selectedAt, av::Millis now);
void insertCompression(std::vector<AudioTarget>& audio, denon::Compression level);
} // namespace sim
