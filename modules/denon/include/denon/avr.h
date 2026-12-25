#pragma once
#include "controls.h"

#include <optional>
#include <string>
#include <string_view>

namespace denon {

// These requests only read state. Denon uses POST for batched XML queries.
struct Query {
    const char* path;
    const char* body; // null for GET
};
extern const Query identity;
extern const Query mainZone;
extern const Query diagnostics;

struct Zone {
    Power power;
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
};

struct Reading {
    Zone zone;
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
bool needsSignal(const Command& command);
// No value means the main zone does not currently report this setting.
std::optional<bool> matches(const Reading& reading, const Command& command);
} // namespace denon
