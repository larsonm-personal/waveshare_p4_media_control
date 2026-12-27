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
struct SetVolume {
    double db;
};
struct SetMute {
    bool muted;
};
using Command = std::variant<SetVolume, SetMute>;

// A host may have already collected the encoder pulses into one gesture.
enum class Batch { collecting, complete };

struct Limits {
    double floorDb = -80.0;
    std::optional<double> ceilingDb;
    double stepDb = 0.5;
};

// A single owner supplies monotonic milliseconds and complete, powered-on
// samples. Call reset on disconnect, standby, source change or missing fields.
class Dial {
public:
    explicit Dial(Limits bounds);
    static constexpr Millis batchMs = 75;
    static constexpr Millis timeoutMs = 1200;
    static constexpr Millis staleMs = 3000;
    static constexpr double maxChangeDb = 3.0;

    void reset(Millis now);
    void observe(Level level, Millis sampledAt, Millis now);
    // On a dark-screen turn, start a fresh read on the same powered route.
    // Further turns adjust the relative change until that read arrives.
    bool wakeTurn(int steps, Millis now);
    bool refreshing() const { return wake.has_value(); }
    double wakeDeltaDb() const { return wake ? wake->deltaDb : 0; }
    bool turn(int steps, Millis now);
    bool setMuted(bool muted, Millis now);
    // Call periodically. An emitted absolute command stays pending until
    // a newer observation confirms it, supersedes it or the deadline expires.
    std::optional<Command> next(Millis now, Batch batch = Batch::collecting);

    const std::optional<Level>& confirmed() const { return seen; }
    const std::optional<Level>& target() const { return desired; }
    bool waiting() const { return sent.has_value(); }
    // Keep the host clock running through a wake read, a batch or a write.
    bool pending() const;
    bool enabled() const { return limits.ceilingDb.has_value(); }

private:
    bool fresh(Millis now);
    bool adjust(double deltaDb, Millis started);
    struct Wake {
        Millis started;
        double deltaDb;
    };
    std::optional<Wake> wake;
    Limits limits;
    std::optional<Level> seen, desired, sent;
    Millis seenAt = 0, sentAt = 0, batchStart = 0;
    std::optional<Millis> ignoreThrough;
};
} // namespace volume
