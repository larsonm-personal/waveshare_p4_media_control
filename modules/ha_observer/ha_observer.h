#pragma once
#include <cstdint>
#include <optional>
#include <string>
#include <string_view>

namespace ha {
using Millis = std::uint64_t;

struct Media {
    Millis position{}, duration{};
    std::string updatedAt; // HA's media_position_updated_at, if supplied.
};

struct State {
    std::string state, source, soundMode, title;
    std::optional<double> volume; // Normalized Home Assistant level, 0..1.
    std::optional<bool> muted;
    std::optional<Media> media;
};

enum class Outcome { pending, ok, retry, stopEntity, stopSession };
struct Reply {
    Outcome outcome{};
    std::string reason{};
    State value{};
};

// Decode the response for the requested ID. Never accept a different entity.
Reply decode(std::string_view expectedId, unsigned status, std::string_view body);

class Entity {
public:
    explicit Entity(const std::string& name) : id(name) {}
    std::string id;
    static constexpr Millis maxAge = 12000;
    static constexpr unsigned maxAttempts = 3;

    // One outstanding read per entity. Use a single monotonic clock.
    void record(Reply reply, Millis started, Millis now);
    const State* current(Millis now) const;
    bool due(Millis now) const;
    bool exhausted() const { return attempts >= maxAttempts; }
    void retry(); // Manual retry after a transient outage only.
    Millis nextPoll() const { return next; }
    Millis sampledAt() const { return stamp; }
    Outcome outcome() const { return last.outcome; }
    const std::string& reason() const { return last.reason; }
    unsigned failures() const { return attempts; }

private:
    Reply last{Outcome::pending};
    Millis stamp = 0, next = 0;
    unsigned attempts = 0;
};
} // namespace ha
