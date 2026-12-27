#pragma once
#include <cstdint>
#include <string>
namespace page_config {
struct HomeBindings;
}
namespace sim {
struct DialDefaults;
struct ButtonState;
struct EquipmentActions;
} // namespace sim
namespace puck {
struct Face;
struct HomePreview {
    const page_config::HomeBindings& actions;
    const sim::ButtonState& state;
    const sim::EquipmentActions& goals;
    std::uint64_t now{};
    bool live{};
};
std::string liveVectors(const Face& current);
std::string dialVectors(const Face& current, const HomePreview& preview,
                        const sim::DialDefaults* draft = nullptr);
} // namespace puck
