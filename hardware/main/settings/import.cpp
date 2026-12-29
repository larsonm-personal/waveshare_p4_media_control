#include "import.h"
#include "account.h"
#include "setup.h"
#include "storage/wheel_store.h"
#include "updates/update_view.h"

namespace maintenance {
SettingsImport edits;

void SettingsImport::discard() {
    proposal.clear();
    approval = {};
    changed.clear();
    sources = {};
    std::string{}.swap(remotePack);
    setup::discard();
    account::session.discard();
}

void SettingsImport::approve() const {
    if (screen == Screen::wifiReview && setup::pending()) {
#ifdef PUCK_BOARD_RELEASE
        start(Screen::saving, [] { return setup::save(job) ? Screen::restarting : Screen::failed; });
#else
        start(Screen::saving, [] { return setup::save(job) ? Screen::menu : Screen::failed; });
#endif
    } else if (screen == Screen::wheelReview && !proposal.empty()) {
        start(Screen::applying, [] {
            const bool saved = edits.changed == "ha"
                                   ? account::apply(edits.proposal)
                                   : edits.wheel->commit(edits.proposal, edits.remotePack, edits.approval);
            edits.discard();
            if (!saved)
                job.fail("Cannot save settings");
            return saved ? Screen::restarting : Screen::failed;
        });
    }
}

void SettingsImport::draw() const {
    using namespace update_view;
    if (screen == Screen::wifiReview)
        return setup::review();
    if (changed == "ha")
        return account::review(proposal);
    line("Apply settings?", 113, &lv_font_montserrat_28);
    line("Changed files", 173, labelFont(), style.dial.secondary);
    line(changed.c_str(), 212, &lv_font_montserrat_20, style.dial.accent);
    line("The puck will restart", 268);
    buttons(layout::settings);
}
} // namespace maintenance
