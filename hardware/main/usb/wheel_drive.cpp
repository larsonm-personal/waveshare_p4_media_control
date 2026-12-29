#include "wheel_drive.h"
#include "files.h"
#include "handsets.h"
#include "settings/account.h"
#include "settings/import.h"
#include "settings/setup.h"
#include <account_files.h>
#include "storage/wheel_store.h"
#include "volume.h"
#include <ff.h>
#include <nlohmann/json.hpp>
#include <cstdio>

namespace maintenance::drive {
namespace {
using namespace wheel_files;

// Only wheel documents go to the simulator editor. Never log user artwork or credentials.
bool publish(wl_handle_t drive, const char* name, const std::string& body, bool locked) {
    const auto path = fatPath(drive, name);
    if (body.size() > maxFile || !refresh(path, body, locked))
        return false;
#ifdef PUCK_OTA_DEMO
    std::printf("OTA doc %s %s %s\n", name, locked ? "ro" : "rw", Json(body).dump(-1, ' ', true).c_str());
#endif
    return true;
}
} // namespace

bool publishWheel(Progress& status, wl_handle_t drive) {
    try {
        for (const auto* directory : {"pages", "pages/setup"}) {
            const auto result = f_mkdir(fatPath(drive, directory).c_str());
            if (result != FR_OK && result != FR_EXIST)
                return status.fail("Cannot prepare pages");
        }
        for (bool locked : {false, true}) {
            const auto files = edits.wheel->files(locked);
            for (size_t i = 0; i < files.size(); ++i) {
                const auto name = locked ? pairs[i].example : pairs[i].live;
                if (!publish(drive, name, files[i], locked))
                    return status.fail("Cannot prepare settings");
            }
            for (const auto& page : locked ? setup_layout::factory : edits.wheel->setupPages()) {
                const auto name = locked ? page.example : page.live;
                if (!publish(drive, name, setup_layout::render(page, locked), locked))
                    return status.fail("Cannot prepare setup");
            }
            const auto name = locked ? ha_enrollment::example : ha_enrollment::live;
            if (!publish(drive, name, ha_enrollment::render(edits.wheel->assignments(), locked), locked))
                return status.fail("Cannot prepare HA file");
        }
        // A full drive or a conflicting handset folder must not prevent USB
        // access to the user's files or the recovery tools.
        if (!publishHandsets(drive))
            std::printf("USB handset files incomplete\n");
        edits.sources = fingerprintHandsets(drive, edits.wheel->handsets());
        return true;
    } catch (const std::exception&) {
        return status.fail("Cannot export settings");
    }
}

bool reviewWheel(Progress& status, wl_handle_t drive, Edit& edit, const device_secret::Entry& token) {
    try {
        const auto& roles = edits.wheel->assignments();
        const auto path = fatPath(drive, ha_enrollment::live);
        std::string accountFile;
        const auto active = ha_enrollment::render(roles, false);
        const bool read = readText(path, accountFile, maxFile);
        // Restore the saved view even if a credential was pasted in the wrong file.
        if ((!read || accountFile != active) && !refresh(path, active, false))
            return status.fail("Cannot restore HA file");
        if (!read)
            return status.fail("Check home_assistant.jsonc");
        const bool accountEdit = accountFile != active || !token.text.empty();
        Files files;
        for (size_t i = 0; i < files.size(); ++i)
            if (!readText(fatPath(drive, pairs[i].live), files[i], maxFile))
                return status.fail("Check live files");
        // Never let a proposed Apply button decide whether to accept its own edit.
        auto next = edits.wheel->setupPages();
        const auto saved = edits.wheel->handsets();
        const auto sources = fingerprintHandsets(drive, saved);
        const bool artworkChanged = sources != edits.sources;
        bool wheelEdit = artworkChanged || files != edits.wheel->files(false);
        for (auto& page : next) {
            std::string file;
            if (!readText(fatPath(drive, page.live), file, maxFile))
                return status.fail(page.live);
            if (file != setup_layout::render(page, false)) {
                setup_layout::read(page, file);
                wheelEdit = true;
            }
        }
        setup_layout::validate(next);
        // One review per eject. Never partially apply unrelated sets of edits.
        if ((accountEdit && wheelEdit) || (setup::pending() && (accountEdit || wheelEdit)))
            return status.fail("Save settings separately");
        if (setup::pending()) {
            edit = Edit::wifi;
            return true;
        }
        if (accountEdit) {
            edits.changed = "ha";
            if (auto* error = account::session.stageFiles(roles, accountFile, token.text, edits.proposal))
                return status.fail(error);
        } else if (wheelEdit) {
            edits.changed = edits.wheel->review(files, next, edits.proposal, artworkChanged);
            if (!edits.proposal.empty()) {
                const auto selected = Json::parse(edits.proposal).value("remotes", Json::object());
                if (const auto* error = preparePack(drive, edits.wheel->handsetBank(), saved, selected,
                                                    edits.sources, sources, edits.remotePack))
                    return status.fail(error);
                edits.approval =
                    edits.wheel->reviewKey(edits.proposal, edits.remotePack, trial::WheelStore::Review::usb);
                if (edits.approval.empty())
                    return status.fail("Settings changed");
            }
        } else {
            return true;
        }
        // Even a comment-only edit takes precedence over an old .bin.
        edit = edits.proposal.empty() ? Edit::unchanged : Edit::settings;
        return true;
    } catch (const setup_layout::InvalidPage& bad) {
        return status.fail(bad.file);
    } catch (const InvalidJson& bad) {
        return status.fail(bad.file);
    } catch (const std::exception&) {
        return status.fail("Invalid wheel settings");
    }
}
} // namespace maintenance::drive
