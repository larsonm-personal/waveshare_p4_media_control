#pragma once
#include "display_store.h"
#include <dial_defaults.h>
#include <wheel_files.h>
#include <button_editor.h>
#include <setup_layout.h>
#include <set>
#include <string_view>

// Board and simulator use the same public wheel for boot, the dial, USB and webmin.
// One NVS record makes multi-file changes visible together on the next boot.
namespace trial {
class WheelStore final : public puck::DisplayStore {
public:
    sim::DialDefaults boot();
    const switch_plan::Roles& assignments() const { return roles; }
    bool load(puck::Settings& settings) override;
    bool save(const puck::Settings& settings) override;
    bool clear() override;
    bool saveShortcuts(const page_config::Shortcuts& shortcuts);

    std::string settingsJson(std::string_view section, wheel_files::ButtonDevices devices) const;
    bool reviewSection(std::string_view section, const std::string& input, std::string& proposal) const;
    wheel_files::Files files(bool templates) const;
    const setup_layout::Layout& setupPages() const { return setup; }
    std::string review(const wheel_files::Files& input, const setup_layout::Layout& next,
                       std::string& proposal) const;
    static bool commit(const std::string& record);

private:
    switch_plan::Roles roles;
    std::set<std::string> linkedLighting;
    // Only boot replaces the controls displayed by the local maintenance panel.
    setup_layout::Layout setup = setup_layout::factory;
    std::string active;
    bool healthy = true;
};
} // namespace trial
