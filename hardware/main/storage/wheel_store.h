#pragma once
#include "display_store.h"
#include "wheel_approval.h"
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
    bool valid() const { return healthy && !resetFailed; }
    bool recovered() const { return fallback; }
    bool resetStock();
    bool restoreFailed() const { return resetFailed; }
    bool saveShortcuts(const page_config::Shortcuts& shortcuts);
    // Same bindings and private layout. Only a reviewed public edit can
    // reuse them after the normal activation and independent readback.
    bool saveEdit(const wheel_files::Edit& edit);

    std::string settingsJson(std::string_view section, wheel_files::ButtonDevices devices) const;
    bool reviewSection(std::string_view section, const std::string& input, std::string& proposal) const;
    wheel_files::Files files(bool templates) const;
    const setup_layout::Layout& setupPages() const { return setup; }
    std::string review(const wheel_files::Files& input, const setup_layout::Layout& next,
                       std::string& proposal, bool artworkChanged) const;
    wheel_files::Json document() const;
    wheel_files::Json handsets() const;
    int handsetBank() const { return bank; }
    enum class Review { editor, usb };
    WheelApproval reviewKey(const std::string& record, const std::string& pack,
                            Review source = Review::editor) const;
    bool commit(const std::string& record, const std::string& pack, const WheelApproval& approved);

private:
    switch_plan::Roles roles;
    puck::Settings factoryDisplay;
    std::set<std::string> linkedLighting;
    // Only boot replaces the controls displayed by the local maintenance panel.
    setup_layout::Layout setup = setup_layout::factory;
    std::string active;
    std::string baseline;
    std::string installedDigest, displaced;
    bool fallback = false;
    bool usbRepair = false;
    bool current() const;
    WheelApproval approvalFor(const std::string& record, const std::string& pack) const;
    bool protectRecovered();
    uint64_t revision{};
    bool persist(const std::string& record, const std::string& pack = {}, const WheelApproval& approved = {},
                 wheel_files::Json* prepared = nullptr);
    int bank = -1;
    bool healthy = true;
    bool resetFailed = false;
    static bool forgetPrevious();
    bool resumeReset();
    bool restoreDefaults(int target);
    int nextBank() const { return bank == 1 ? 0 : 1; }
};
} // namespace trial
