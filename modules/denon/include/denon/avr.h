#pragma once
#include "controls.h"

#include <cstddef>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace denon {

inline constexpr std::size_t maxReplyBytes = 256 * 1024;

enum class SendResult {
    skipped,      // No command issued.
    acknowledged, // HTTP 200. Verify the setting by reading it back.
    uncertain     // The command may have landed despite a missing or invalid reply.
};

struct Query {
    const char* path;
    const char* body; // null for GET
};
// These requests only read state. Denon uses POST for batched XML queries.
extern const Query identity;
extern const Query mainZone;
extern const Query diagnostics;
extern const Query inputSettings;

// The optional Web Control menu uses a different port on the same receiver.
inline constexpr unsigned short webControlPort = 11080;
extern const Query sourceNames;
extern const Query inputAssign;

struct InputInfo {
    std::string source; // Factory function, never a user-supplied alias.
    std::string label;
    std::optional<bool> visible;
    std::string factoryName;       // Deviceinfo DefaultName matches Web Control's Default.
    std::optional<int> hdmiPort{}; // Zero means explicitly unassigned. Missing means unknown.
};
using InputList = std::vector<InputInfo>;
// Only sources advertised for the main zone. Empty means no usable list.
InputList parseInputs(std::string_view device, std::string_view settings);
// Decode a fresh Input Assign snapshot. This reports configuration, never cable detection.
void parseHdmiAssignments(InputList& inputs, std::string_view names, std::string_view assignments);

struct Zone {
    Power power{};
    std::string input;
    std::optional<double> volumeDb;
    std::optional<bool> muted;
    std::string listeningMode;
};

struct Signal {
    std::string codec;
    std::string sampleRate;
    std::string hdmiIn;
    std::string hdmiOut;
    std::optional<Compression> compression{};
    std::optional<DynamicVolume> dynamicVolume{};
    std::optional<bool> loudness{};
    std::optional<bool> dynamicEq{};
    // Active input positions, independent of speaker assignment or processing.
    std::vector<std::string> channels{};
    std::string hdrIn{};
    std::string hdrOut{};
};

struct Reading {
    Zone zone{};
    std::optional<Signal> signal;
};

// A missing reply is never evidence of standby. Zone fields can retain
// last-used settings in standby. Only show a signal while the zone is on.
std::optional<std::string> parseModel(std::string_view xml);
std::optional<Zone> parseZone(std::string_view xml);
std::optional<Signal> parseSignal(std::string_view xml);
// Only associate diagnostics with an active, identified input and stable mode.
bool canReadSignal(const Zone& zone);
bool sameSignalSource(const Zone& before, const Zone& after);
// A guarded write also requires a known, unchanged volume and mute state.
bool sameControlState(const Zone& expected, const Zone& current);
bool needsSignal(const Command& command);
// A short reason for disabling the picker or a specific level, or nullptr.
const char* compressionBlock(const Reading& reading, std::optional<Compression> level = {});
// No value means this target cannot be checked on the current signal.
// Raw readings remain available for display, including retained compression levels.
std::optional<bool> matches(const Reading& reading, const Command& command);
} // namespace denon
