#pragma once
#include <output_log.h>
#include <set>

namespace sim {
// Each enabled tap may dispatch once. A receipt is never an outlet observation.
class LightingButtons {
public:
    enum class Result { accepted, uncertain, refused };
    const char* blocked(const std::string& role, bool online) const;
    const std::string& message() const { return notice; }
    void press(const std::string& role, puck::Millis now, const puck::OutputLog& log);
    void finish(Result result, puck::Millis now, const puck::OutputLog& log);
    const std::string& pending() const { return active; }
    puck::Millis noticeRemaining(puck::Millis now) const { return until > now ? until - now : 0; }
    std::set<std::string> linked; // Only the public names of approved roles.
private:
    std::string active, notice;
    puck::Millis until = 0;
};
} // namespace sim
