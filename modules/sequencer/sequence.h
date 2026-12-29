#pragma once
#include "switch_targets.h"
#include <cstddef>
#include <cstdint>
#include <functional>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace av {
using Millis = std::uint64_t;
enum class Power { unknown, off, on };
enum class Goal { leave, off, on };
enum class Device { none, receiver, tv, input, outlet, audio, tvInput };

struct Target {
    Goal receiver = Goal::leave, tv = Goal::leave;
    std::string input; // Empty leaves the current route alone.
    switch_plan::Phases switches;
    std::string tvInput{}; // Read-only. An empty ID skips this check.
};

struct Policy {
    switch_plan::Targets guard; // Required off targets for any receiver power change.
    Millis offLead = 0;
    Millis timeout = 4000;
    bool linkedTv = false;    // A TV power change may also switch the receiver.
    unsigned maxAttempts = 3; // Includes the first attempt.
};

// Stamp a poll when it starts, and pass the receive time as now. Use
// the start for ordering and expiry, the receipt for safety intervals.
constexpr Millis maxAge = 5000;
template <class T> class Reading {
public:
    bool record(const T& value, Millis stamp, Millis now) {
        if (stamp > now || now - stamp >= maxAge || (last && stamp <= *last))
            return false;
        if (!last || value != data || now - *last >= maxAge)
            changed = now;
        data = value;
        last = stamp;
        return true;
    }
    T at(Millis now) const {
        return last && now >= changed && now >= *last && now - *last < maxAge ? data : T{};
    }
    bool predates(Millis when) const { return !last || *last < when; }
    bool expired(Millis now) const { return last && now >= *last && now - *last >= maxAge; }
    Millis since() const { return changed; }
    std::optional<Millis> started() const { return last; }

private:
    T data{};
    Millis changed = 0;
    std::optional<Millis> last;
};

// A foreground app without an external port is distinct from missing feedback.
struct TvSource {
    std::string input{};
    bool app = false;
    bool operator!=(const TvSource& other) const { return input != other.input || app != other.app; }
};

struct State {
    Reading<Power> receiver, tv;
    Reading<std::string> input;
    Reading<std::string> codec; // Diagnostics can be older than the input poll.
    std::vector<Reading<Power>> switches;
    Reading<TvSource> tvSource{};

    TvSource activeTvSource(Millis now) const {
        return tv.at(now) == Power::on && tvSource.since() >= tv.since() ? tvSource.at(now) : TvSource{};
    }

    const Reading<Power>& outlet(std::size_t slot) const {
        static const Reading<Power> missing;
        return slot < switches.size() ? switches[slot] : missing;
    }
};

enum class Phase { ready, send, confirming, missing, settling, lead, finishing, skipped, failed };
struct Command {
    Device device = Device::none;
    Power power = Power::unknown;
    std::string input{};
    std::string setting{}; // Optional audio adjustment, identified by the caller.
    std::size_t slot = 0;  // Device::outlet only, including while awaiting a reply.
    bool required = true;
    std::size_t group = 0; // Source sub-scene for outlet diagnostics.
};
struct Decision {
    Phase phase{};
    // During lead this names the guarded power change. Only send is actionable.
    Command command{};
    Millis remaining = 0;
    unsigned attempt = 0; // While a write is in flight this counts confirmation intervals.
};

Decision plan(const Target& t, const State& s, Millis now, const Policy& policy);

// The owner may need a fresh signal before it can name the next adjustment.
// The sequencer always checks the route and switches before asking.
struct AudioStep {
    enum class Status { current, missing, waiting, failed };
    std::string_view setting{};
    Status status = Status::current;
    Millis remaining = 0; // Observation window, independent of write attempts.
};
using AudioCheck = std::function<AudioStep()>;

class Sequence {
public:
    explicit Sequence(const Policy& policy = {}) : policy(policy) {}
    // Count optional settings when sizing the deadline for the complete scene.
    void start(Target target, Millis now, std::size_t settings = 0);
    // Run this worker on the caller's timer. Dispatch only a returned 'send'.
    // Pass the first audio setting that still differs, or an empty key.
    // Report any accepted write still awaiting a fresh device observation.
    // A replacement target must account for that write before it can finish.
    Decision poll(const State& seen, Millis now, std::string_view audio = {}, const Command& inFlight = {});
    Decision pollWithAudio(const State& seen, Millis now, const Command& inFlight, const AudioCheck& check);
    const Decision& status() const { return current; }

private:
    Policy policy;
    std::optional<Target> desired;
    struct Pending {
        Command command;
        unsigned attempt = 0;
        Millis deadline = 0;
        bool sent = false;
    };
    Pending equipment;
    std::vector<Pending> outlets;
    Pending& budget(const Command& cmd);
    Decision waitForWrite(const Command& command, Millis now);
    Decision exhausted(Pending& pending);
    Decision advance(const State& seen, Millis now, const AudioCheck& check);
    Millis stopAt = 0, inheritedUntil = 0;
    Decision current{Phase::ready};
};
} // namespace av
