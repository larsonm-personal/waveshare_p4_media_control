#pragma once
#include <string>

namespace trial {
class WheelStore;
}
namespace maintenance {
// A proposal is private to settings. A firmware review never contains edits.
struct SettingsImport {
    trial::WheelStore* wheel{};
    std::string proposal, changed;
    void discard();
    void approve() const;
    void draw() const;
};
extern SettingsImport edits;
} // namespace maintenance
