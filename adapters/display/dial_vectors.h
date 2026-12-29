#pragma once
#include <cstdint>
#include <string>
#include <nlohmann/json_fwd.hpp>
#include <functional>
namespace page_config {
struct HomeBindings;
}
namespace sim {
struct DialDefaults;
struct ButtonState;
struct ButtonFeedback;
} // namespace sim
namespace puck {
struct Face;
namespace ui {
class Presenter;
}
nlohmann::json drawCommands(const ui::Presenter& plan);
struct HomePreview {
    HomePreview(const page_config::HomeBindings& bindings, const sim::ButtonState& sample,
                const sim::ButtonFeedback& status, std::uint64_t at, bool connected,
                std::uint64_t revision = 0)
        : actions(bindings), state(sample), feedback(status), now(at), live(connected), base(revision) {}
    const page_config::HomeBindings& actions;
    const sim::ButtonState& state;
    const sim::ButtonFeedback& feedback;
    std::uint64_t now{};
    bool live{};
    std::uint64_t base{};
};
std::string liveVectors(const Face& current);
using MeasurePage = std::function<void(const std::function<void()>&)>;
using HandsetPage = std::function<const Face&(bool)>;
nlohmann::json previewCommands(const Face&, const HomePreview&, const sim::DialDefaults* = nullptr,
                               const MeasurePage& = {}, const HandsetPage& = {});
std::string dialVectors(const Face& current, const HomePreview& preview,
                        const sim::DialDefaults* draft = nullptr);
} // namespace puck
