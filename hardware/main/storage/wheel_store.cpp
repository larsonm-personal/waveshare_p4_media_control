#include "wheel_store.h"
#include "wheel_record.h"
#include "display_nvs.h"
#include "remote_store/records.h"
#include "remote_store/handset_digest.h"
#include <puck_documents.hpp>
#include <image_remote.h>
#include <sstream>
#include <enrollment.h>
#include <scene_config.h>
#include <scene_properties.h>
#include <shortcut_json.h>
#include <nlohmann/json.hpp>
#include <algorithm>
#include <cstdio>
#include <utility>

namespace trial {
namespace {
using sim::Json;
using wheel_record::key;
using wheel_record::readRecord;
using wheel_record::space;

// One record keeps simultaneous wheel and setup edits atomic. Include the
// existing layout on every other write, including Webmin and shortcut saves.
std::string proposedRecord(Json& wheel, const setup_layout::Layout& setup) {
    setup_layout::store(wheel, setup);
    auto result = wheel.dump();
    if (result.size() > wheel_files::maxRecord)
        throw std::runtime_error("Wheel too large");
    return result;
}
// Re-open the exact candidate record, including any slot copied from an
// installed bank. The compressed bytes and SVG stay with the storage owner.
Json assetFacts(std::string_view record) {
    const auto data = remote_store::inflateRecord(record);
    const auto length = remote_store::word(data, 0);
    if (!length || length > remote_store::maxMap || length >= data.size() - 4 ||
        data.size() - 4 - length > remote_store::maxSvg)
        throw std::runtime_error("Invalid handset documents");
    std::istringstream input(data.substr(4, length));
    const auto document = image_remote::readDocument(input);
    const auto profile = image_remote::parse(document);
    const auto svg = std::string_view(data).substr(4 + length);
    return {{"id", profile.id},
            {"device", document.at("device")},
            {"revision", profile.revision},
            {"width", profile.image.width},
            {"height", profile.image.height},
            {"buttons", profile.buttons.size()},
            {"map_bytes", length},
            {"svg_bytes", svg.size()},
            {"digest", profile.image.sha256},
            {"drawing", remote_store::checksum(svg)}};
}
} // namespace

sim::DialDefaults WheelStore::boot() {
    auto dial = wheel_files::dial(sim::factorySettings());
    factoryDisplay = dial.settings;
    ++revision;
    bank = -1;
    active.clear();
    installedDigest.clear();
    displaced.clear();
    fallback = false;
    setup = setup_layout::factory;
    bool lost = false;
    usbRepair = false;
    healthy = readRecord(active, key, &lost);
    try {
        resetFailed = !resumeReset();
    } catch (const std::exception&) {
        resetFailed = true;
    }
    // Decode into temporaries. A bad selector, boot interrupted during
    // activation or a failed reload must not publish half a configuration.
    const auto open = [&](const std::string& record) {
        try {
            auto wheel = Json::parse(record);
            const auto slot = wheel_record::bank(wheel);
            std::string proof;
            if (slot >= 0) {
                proof = wheel.at(wheel_record::selector).at(1).get<std::string>();
                if (remote_store::checksum(remote_store::installed(slot)) != proof)
                    return false;
                wheel.erase(wheel_record::selector);
            }
            auto text = wheel.dump();
            if (text.size() > wheel_files::maxRecord)
                return false;
            auto layout = setup_layout::factory;
            setup_layout::restore(wheel, layout);
            wheel.erase("setup");
            puck::abi::Documents{}.check(wheel.dump(), PK_SECTION_WHEEL, false);
            auto next = wheel_files::dial(wheel);
            dial = std::move(next);
            setup = std::move(layout);
            bank = slot;
            installedDigest.swap(proof);
            active.swap(text);
            return true;
        } catch (const std::exception&) {
            return false;
        }
    };
    try {
        baseline = remote_store::checksum(active);
        const bool empty = healthy && active.empty();
        if (!healthy || empty || !open(active)) {
            std::string prior;
            const bool previous = wheel_record::readRecord(prior, wheel_record::previous);
            fallback = previous && !prior.empty() && open(prior);
            healthy = fallback || (empty && previous && prior.empty());
            usbRepair = !healthy && !resetFailed && lost && previous && prior.empty();
            if (fallback) {
                displaced = std::move(baseline);
                baseline = remote_store::checksum(prior);
                std::puts("OTA wheel recovered previous approval");
            }
        }
    } catch (const std::exception&) {
        healthy = false;
    }
    if (!healthy) {
        setup = setup_layout::factory;
        bank = -1;
        installedDigest.clear();
        active.clear();
        std::printf("OTA wheel invalid\n");
    } else if (!active.empty()) {
        if (bank >= 0)
            std::printf("Remote pack active %d\n", bank);
        std::puts("OTA wheel restored");
    }
    roles = dial;
    // A broken private record cannot invalidate the public room.
    linkedLighting.clear();
    try {
        if (const auto account = ha_enrollment::switchAccount(roles)) {
            for (const auto& id : account->entities)
                dial.switchLinks.push_back(id.empty() ? sim::SwitchLink::unlinked : sim::SwitchLink::linked);
            for (const auto& [role, id] : account->lighting)
                linkedLighting.insert(role);
        }
    } catch (const std::exception&) {
        dial.switchLinks.assign(roles.switches.size(), sim::SwitchLink::invalid);
    }
    return dial;
}

bool WheelStore::load(puck::Settings& settings) {
    return healthy && (!active.empty() || DisplayNvs{}.load(settings));
}

static bool writeRecord(const std::string& record, const char* name = key) {
    auto storage = nvs::open_nvs_handle(space, NVS_READWRITE);
    if (!storage || record.empty() || record.size() > wheel_record::storageBytes)
        return false;
    const auto result = storage->set_blob(name, record.data(), record.size());
    // Removing an old damaged blob may report NOT_FOUND after writing its
    // replacement. Require an exact independent read in both cases.
    if ((result != ESP_OK && result != ESP_ERR_NVS_NOT_FOUND) || storage->commit() != ESP_OK)
        return false;
    std::string saved;
    return readRecord(saved, name) && saved == record;
}

bool WheelStore::forgetPrevious() {
    auto storage = nvs::open_nvs_handle(space, NVS_READWRITE);
    if (!storage)
        return false;
    const auto result = storage->erase_item(wheel_record::previous);
    return (result == ESP_OK || result == ESP_ERR_NVS_NOT_FOUND) && storage->commit() == ESP_OK;
}

bool WheelStore::current() const {
    std::string saved;
    if (!readRecord(saved) || remote_store::checksum(saved) != (fallback ? displaced : baseline))
        return false;
    if (usbRepair && (!readRecord(saved, wheel_record::previous) || !saved.empty()))
        return false;
    if (fallback && (!readRecord(saved, wheel_record::previous) || remote_store::checksum(saved) != baseline))
        return false;
    if (bank >= 0 && remote_store::checksum(remote_store::installed(bank)) != installedDigest)
        return false;
    return true;
}

bool WheelStore::protectRecovered() {
    if (!fallback)
        return true;
    // Re-select the known-good combination before writing into a damaged
    // slot. Even a byte-for-byte repair must not revive its old selector
    // if power is lost before the new wheel is approved and activated.
    std::string saved;
    if (!current() || !readRecord(saved, wheel_record::previous) ||
        remote_store::checksum(saved) != baseline || !writeRecord(saved))
        return false;
    displaced.clear();
    fallback = false;
    return true;
}

// An approval is valid only at the captured generation, for the exact
// active combination and for the exact bytes submitted for activation.
WheelApproval WheelStore::reviewKey(const std::string& record, const std::string& pack, Review source) const {
    if ((!valid() && !(usbRepair && source == Review::usb)) || record.empty() ||
        record.size() > wheel_files::maxRecord || pack.size() > remote_store::bankBytes)
        return {};
    try {
        // Revalidate the actual activation bytes, including the private
        // layout. Only the public, selector-free wheel may enter policy.
        auto candidate = Json::parse(record);
        auto layout = setup_layout::factory;
        setup_layout::restore(candidate, layout);
        candidate.erase("setup");
        puck::abi::Documents{}.check(candidate.dump(), PK_SECTION_WHEEL, false);
        if (!candidate.at("pages").is_object() || !candidate.at("scenes").is_array())
            return {};
        return approvalFor(record, pack);
    } catch (const std::exception&) {
        return {};
    }
}

WheelApproval WheelStore::approvalFor(const std::string& record, const std::string& pack) const {
    if ((!valid() && !usbRepair) || !current())
        return {};
    return {revision, std::to_string(bank) + "/" + baseline + installedDigest +
                          remote_store::checksum(record) + remote_store::checksum(pack)};
}

bool WheelStore::commit(const std::string& record, const std::string& pack, const WheelApproval& approved) {
    return !approved.empty() && persist(record, pack, approved);
}

bool WheelStore::persist(const std::string& record, const std::string& pack, const WheelApproval& approved,
                         Json* prepared) {
    try {
        if (revision == UINT64_MAX || record.empty() || record.size() > wheel_files::maxRecord)
            return false;
        const auto permitted = [&] {
            // A locally confirmed reset supplies a stock pack without an
            // editor token. It must work even with a damaged active bank.
            if (approved.empty())
                return !pack.empty() || (valid() && current());
            return approved.generation == revision && approved == approvalFor(record, pack);
        };
        if (!permitted())
            return false;
        const auto next = pack.empty() ? bank : nextBank();
        if (prepared && prepared->dump() != record)
            return false;
        auto wheel = prepared ? std::move(*prepared) : Json::parse(record);
        if (wheel.contains(wheel_record::selector))
            return false;
        auto proof = pack.empty() ? installedDigest : remote_store::checksum(pack);
        if (next >= 0)
            wheel[wheel_record::selector] = Json::array({next, proof});
        const auto bytes = next >= 0 ? wheel.dump() : record;
        if (bytes.size() > wheel_record::storageBytes)
            return false;
        uint64_t nextRevision = revision + 1;
        auto fingerprint = remote_store::checksum(bytes);
        if (!pack.empty()) {
            const auto generation = approved.empty() ? revision : approved.generation;
            const auto plan = puck::abi::Documents().assets(pack, wheel.value("remotes", Json::object()),
                                                            generation, revision, assetFacts);
            nextRevision = plan.generation;
            if (!permitted())
                return false;
            // Keep a copy of the approved selector with the last bank it
            // names. Ordinary display and shortcut saves leave it alone.
            if (fallback) {
                if (!protectRecovered())
                    return false;
            } else if (!approved.empty() && bank >= 0) {
                std::string previous;
                if (!readRecord(previous) || remote_store::checksum(previous) != baseline ||
                    !writeRecord(previous, wheel_record::previous))
                    return false;
            }
            if (!permitted() || !remote_store::writeVerified(next, pack))
                return false;
            std::printf("Remote pack verified %d %u bytes\n", next, unsigned(pack.size()));
        }
        // This single record is the activation point. Before it, the
        // previously selected bank still has exactly its approved bytes.
        if (!permitted() || !writeRecord(bytes))
            return false;
        baseline.swap(fingerprint);
        installedDigest.swap(proof);
        bank = next;
        fallback = false;
        usbRepair = false;
        revision = nextRevision;
        return true;
    } catch (const std::exception&) {
        return false;
    }
}

bool WheelStore::save(const puck::Settings& settings) {
    if (!valid())
        return false;
    if (active.empty()) {
        if (revision == UINT64_MAX || !DisplayNvs{}.save(settings))
            return false;
        ++revision;
        return true;
    }
    auto doc = Json::parse(active);
    doc["display"].update(sim::displaySettings(settings));
    auto record = doc.dump();
    if (!persist(record))
        return false;
    active.swap(record);
    return true;
}

bool WheelStore::saveEdit(const wheel_files::Edit& edit) {
    if (edit.reload() || !edit.value().is_object() || !valid() || recovered() || bank < 0 ||
        !edit.matches(document()))
        return false;
    auto candidate = edit.value();
    auto record = proposedRecord(candidate, setup);
    // Edit already checked the exact public document. Only the currently
    // installed native setup was added above. Bind both to the active bank,
    // and require the prepared tree to reproduce the approved record.
    const auto approval = approvalFor(record, {});
    if (approval.empty() || !persist(record, {}, approval, &candidate))
        return false;
    // writeRecord compared a second read to the exact approved bytes.
    // Neither the selected pack nor the assignment list has changed.
    active.swap(record);
    return true;
}

bool WheelStore::saveShortcuts(const page_config::Shortcuts& shortcuts) {
    if (!healthy)
        return false;
    try {
        // The on-dial editor only offers targets from the validated room. Rebuilding
        // the entire scene graph here overflows the LVGL task's stack.
        auto doc = document();
        auto& entries = doc.at("pages")["shortcuts"];
        entries = page_config::writeShortcuts(shortcuts);
        page_config::readShortcuts(entries, sim::sceneIds(doc.at("scenes")));
        wheel_files::render(doc); // The edited file must still fit on the USB drive.
        auto record = proposedRecord(doc, setup);
        if (!persist(record))
            return false;
        active.swap(record);
        return true;
    } catch (const std::exception&) {
        return false;
    }
}

std::string WheelStore::settingsJson(std::string_view section, wheel_files::ButtonDevices devices) const {
    auto wheel = document();
    if (section == "display")
        return wheel.at("display").dump();
    if (section == "scenes") {
        Json groups = Json::array();
        for (const auto& [id, group] : wheel["subscenes"].items())
            groups.push_back({{"id", id}, {"label", group.at("label")}});
        return Json{{"scenes", wheel.at("scenes")},
                    {"groups", std::move(groups)},
                    {"bindings", sim::sceneFields(wheel)}}
            .dump(-1, ' ', true);
    }
    if (section == "room") {
        Json choices = Json::array();
        for (const auto& scene : wheel.at("scenes"))
            choices.push_back({{"id", scene.at("id")}, {"label", scene.at("label")}});
        auto parts = wheel_files::split(std::move(wheel));
        Json data;
        data["room"] = std::move(parts.at("room"));
        data["scenes"] = std::move(choices);
        return data.dump(-1, ' ', true);
    }
    if (section != "pages")
        return {};
    devices.lighting = &linkedLighting;
    return wheel_files::buttonEditor(std::move(wheel.at("pages")), wheel.at("scenes"), roles, devices)
        .dump(-1, ' ', true);
}

bool WheelStore::reviewSection(std::string_view section, const std::string& input,
                               std::string& proposal) const {
    try {
        const auto base = revision;
        const auto saved = document();
        auto edited = wheel_files::withSection(saved, section, input, base, revision);
        if (!wheel_files::changes(saved, edited, base, revision).empty())
            proposal = proposedRecord(edited, setup);
        return true;
    } catch (const std::exception&) {
        return false;
    }
}

wheel_files::Files WheelStore::files(bool templates) const {
    if (templates)
        return wheel_files::render(sim::factorySettings(), true);
    return wheel_files::render(document());
}

Json WheelStore::document() const {
    if (!active.empty()) {
        auto doc = Json::parse(active);
        doc.erase("setup"); // USB-only controls never enter the Webmin editor.
        return doc;
    }
    auto doc = sim::factorySettings();
    // The first shortcut can be saved on the small display task. Reuse the
    // decoded defaults from boot and overlay any saved dial preferences.
    auto settings = factoryDisplay;
    if (DisplayNvs{}.load(settings))
        doc["display"].update(sim::displaySettings(settings));
    return doc;
}

Json WheelStore::handsets() const {
    return document().value("remotes", Json::object());
}

std::string WheelStore::review(const wheel_files::Files& input, const setup_layout::Layout& next,
                               std::string& proposal, bool artworkChanged) const {
    const auto base = revision;
    auto candidate = wheel_files::read(input);
    auto changed = wheel_files::changes(document(), candidate, base, revision);
    if (artworkChanged)
        changed += changed.empty() ? "remotes" : ", remotes";
    if (!std::equal(setup.begin(), setup.end(), next.begin(), setup_layout::same))
        changed += changed.empty() ? "setup" : ", setup";
    if (!changed.empty())
        proposal = proposedRecord(candidate, next);
    return changed;
}
} // namespace trial
