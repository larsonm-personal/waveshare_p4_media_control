#include "equipment_actions.h"

namespace sim {
using denon::Compression;
using puck::Millis;
using puck::OutputLog;

bool CompressionSource::matches(const denon::Reading* reading) const {
    return reading && denon::sameSignalSource(zone, reading->zone) && reading->signal &&
           codec == reading->signal->codec;
}

void CompressionGoal::configure(const av::Policy& timing) {
    *this = {};
    limit = timing.maxAttempts;
    timeout = timing.timeout;
}

void CompressionGoal::finish(Millis now, const OutputLog& log, const std::string& result) {
    notice = std::string("DRC ") + denon::name(goal->level) + " " + result;
    until = now + 2500;
    log.line(now, std::string("Denon compression ") + denon::name(goal->level) + " " + result);
    goal.reset();
}

void CompressionGoal::cancel(Millis now, const OutputLog& log, const char* reason) {
    if (goal)
        finish(now, log, std::string("cancelled. ") + reason);
    until = 0;
}

bool CompressionGoal::request(Compression level, const denon::Reading& reading, Millis now,
                              const OutputLog& log) {
    if (denon::compressionBlock(reading, level))
        return false;
    if (goal && goal->level == level && goal->source.matches(&reading))
        return false; // A double tap must not restart the budget.
    cancel(now, log, "New target");
    goal = Goal{level, {reading.zone, reading.signal->codec}};
    return true;
}

std::optional<Compression> CompressionGoal::poll(const denon::Reading* reading, Millis now,
                                                 const OutputLog& log, bool allowSend) {
    if (!goal)
        return {};
    if (!goal->source.matches(reading)) {
        cancel(now, log, "Source changed or unavailable");
        return {};
    }
    const auto level = goal->level;
    if (const auto reason = denon::compressionBlock(*reading, level)) {
        cancel(now, log, reason);
        return {};
    }
    if (denon::matches(*reading, level).value_or(false)) {
        finish(now, log, goal->attempts ? "confirmed" : "already set");
        return {};
    }
    if (now < goal->due)
        return {};
    if (goal->attempts >= limit) {
        finish(now, log, "timed out");
        return {};
    }
    if (!allowSend)
        return {};
    ++goal->attempts;
    goal->due = now + timeout;
    return level;
}

void CompressionGoal::sent(Millis now, const OutputLog& log, const char* channel, bool lostReply) {
    if (!goal)
        return;
    std::string prefix;
    if (goal->attempts > 1)
        prefix = "Retry " + std::to_string(goal->attempts - 1) + "/" + std::to_string(limit - 1) + ". ";
    log.line(now, prefix + "Sent Denon compression " + denon::name(goal->level) + " via " + channel +
                      (lostReply ? ". Reply lost" : "") + ". Check within " + std::to_string(timeout) +
                      " ms");
}
} // namespace sim
