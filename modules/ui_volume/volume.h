#pragma once
#include <cstdint>
#include <optional>
#include <variant>

namespace volume {
using Millis = std::uint64_t;

struct Level {
    double db;
    bool muted;
};
struct SetVolume { double db; };
struct SetMute { bool muted; };
using Command = std::variant<SetVolume, SetMute>;

struct Limits {
    double floorDb;
    std::optional<double> ceilingDb;
    double stepDb = 0.5;
};

// A single owner supplies monotonic milliseconds and complete, powered-on
// samples. Call reset on disconnect, standby, source change or missing fields.
class Dial {
public:
    explicit Dial(Limits limits);
    static constexpr Millis batchMs = 75;
    static constexpr Millis timeoutMs = 1200;
    static constexpr Millis staleMs = 3000;
    static constexpr double maxChangeDb = 3.0;

    void reset(Millis now);
    void observe(Level level, Millis sampledAt, Millis now);
    bool turn(int steps, Millis now);
    bool setMuted(bool muted, Millis now);
    // Call periodically. An emitted absolute command stays pending until
    // a newer observation confirms it, supersedes it or the deadline expires.
    std::optional<Command> next(Millis now);

    const std::optional<Level>& confirmed() const { return seen; }
    const std::optional<Level>& target() const { return desired; }
    bool waiting() const { return sent.has_value(); }
    bool enabled() const { return limits.ceilingDb.has_value(); }

private:
    bool fresh(Millis now);
    Limits limits;
    std::optional<Level> seen, desired, sent;
    Millis seenAt = 0, sentAt = 0, batchStart = 0;
    std::optional<Millis> ignoreThrough;
};
} // namespace volume
