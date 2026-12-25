#pragma once
#include <cstddef>
#include <cstdint>
#include <optional>
#include <string>
#include <string_view>

namespace av {
using Millis = std::uint64_t;
enum class Power { unknown, off, on };
enum class Goal { leave, off, on };
enum class Device { none, receiver, tv, input, subA, subB, audio };

struct Target {
    Goal receiver = Goal::leave, tv = Goal::leave;
    std::string input; // Empty leaves the current route alone.
    bool sound = false;
};

struct Timing {
    Millis onDelay = 3000, offLead = 3000;
    Millis timeout = 4000;
    bool linkedTv = false; // A TV power change may also switch the receiver.
    unsigned maxAttempts = 3; // Includes the first attempt.
};

// Stamp a poll when it starts, and pass the receive time as now. Use
// the start for ordering and expiry, the receipt for safety intervals.
constexpr Millis maxAge = 5000;
template<class T> class Reading {
public:
    bool record(const T& value, Millis stamp, Millis now) {
        if (stamp > now || now - stamp >= maxAge || (last && stamp <= *last)) return false;
        if (!last || value != data || now - *last >= maxAge) changed = now;
        data = value;
        last = stamp;
        return true;
    }
    T at(Millis now) const {
        return last && now >= changed && now >= *last && now - *last < maxAge ? data : T{};
    }
    bool predates(Millis when) const { return !last || *last < when; }
    Millis since() const { return changed; }
private:
    T data{};
    Millis changed = 0;
    std::optional<Millis> last;
};

struct State {
    Reading<Power> receiver, tv, subA, subB;
    Reading<std::string> input;
};

enum class Phase { ready, send, confirming, missing, settling, lead, failed };
struct Command {
    Device device = Device::none;
    Power power = Power::unknown;
    std::string input{};
    std::string setting{}; // Optional audio adjustment, identified by the caller.
};
struct Decision {
    Phase phase;
    Command command{};
    Millis remaining = 0;
    unsigned attempt = 0;
};

Decision plan(const Target&, const State&, Millis now, Timing);

class Sequence {
public:
    explicit Sequence(Timing policy = {}) : timing(policy) {}
    // Count optional settings when sizing the deadline for the complete scene.
    void start(Target target, Millis now, std::size_t settings = 0);
    // Run this worker on the caller's timer. Dispatch only a returned 'send'.
    // Pass the first audio setting that still differs, or an empty key.
    Decision poll(const State& seen, Millis now, std::string_view audio = {});
    const Decision& status() const { return current; }
private:
    Timing timing;
    std::optional<Target> desired;
    bool sent = false;
    Millis retryAt = 0, stopAt = 0;
    Decision current{Phase::ready};
};
} // namespace av
