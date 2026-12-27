#include "wheel_store.h"
#include "wheel_record.h"
#include "display_nvs.h"
#include "remote_store/records.h"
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

Json current(const std::string& active) {
    if (!active.empty()) {
        auto doc = Json::parse(active);
        doc.erase("setup"); // USB-only controls never enter the Webmin editor.
        return doc;
    }
    auto doc = sim::factorySettings();
    // Older firmware and dials with no USB override use the six-value record.
    auto settings = sim::factoryDial().settings;
    if (DisplayNvs{}.load(settings))
        doc["display"].update(sim::displaySettings(settings));
    return doc;
}

// One record keeps simultaneous wheel and setup edits atomic. Include the
// existing layout on every other write, including Webmin and shortcut saves.
std::string proposedRecord(Json& wheel, const setup_layout::Layout& setup) {
    setup_layout::store(wheel, setup);
    auto result = wheel.dump();
    if (result.size() > wheel_files::maxRecord)
        throw std::runtime_error("Wheel too large");
    return result;
}
} // namespace

sim::DialDefaults WheelStore::boot() {
    // Validate the embedded JSON once on the startup stack. Its first use can
    // otherwise happen inside a shortcut save on the much smaller display task.
    sim::factorySettings();
    auto dial = sim::factoryDial();
    try {
        healthy = readRecord(active);
        resetFailed = !resumeReset();
        if (healthy && !active.empty()) {
            auto wheel = Json::parse(active);
            // The private bank selector travels with the approved wheel in
            // NVS. Never expose it as a user-editable room setting.
            bank = wheel_record::bank(wheel);
            if (bank >= 0) {
                wheel.erase(wheel_record::selector);
                active = wheel.dump();
                std::printf("Remote pack active %d\n", bank);
            }
            setup_layout::restore(wheel, setup);
            wheel.erase("setup");
            dial = wheel_files::dial(wheel);
            std::printf("OTA wheel restored\n");
        }
    } catch (const std::exception&) {
        healthy = false;
    }
    if (!healthy) {
        setup = setup_layout::factory;
        bank = -1;
        active.clear();
        std::printf("OTA wheel invalid\n");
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

static bool writeRecord(const std::string& record) {
    auto storage = nvs::open_nvs_handle(space, NVS_READWRITE);
    if (!storage || record.size() > wheel_files::maxRecord)
        return false;
    const auto result = storage->set_blob(key, record.data(), record.size());
    if (result == ESP_OK)
        return storage->commit() == ESP_OK;
    // NVS can report a missing chunk while removing a damaged old blob after
    // writing its replacement. Only accept the exact record we can read back.
    if (result == ESP_ERR_NVS_NOT_FOUND && storage->commit() == ESP_OK) {
        std::string saved;
        return readRecord(saved) && saved == record;
    }
    std::printf("Wheel write failed: %s\n", esp_err_to_name(result));
    return false;
}

bool WheelStore::commit(const std::string& record, const std::string& pack) const {
    if (pack.empty() && bank < 0)
        return writeRecord(record);
    try {
        // Finish and read back the other copy first. A power cut before the
        // single NVS commit leaves the previous settings and bank together.
        const int next = pack.empty() ? bank : nextBank();
        auto wheel = Json::parse(record);
        wheel[wheel_record::selector] = next;
        const auto saved = wheel.dump();
        if (saved.size() > wheel_files::maxRecord)
            return false;
        if (!pack.empty()) {
            if (!remote_store::writeVerified(next, pack))
                return false;
            std::printf("Remote pack verified %d %u bytes\n", next, unsigned(pack.size()));
        }
        return writeRecord(saved);
    } catch (const std::exception&) {
        return false;
    }
}

bool WheelStore::save(const puck::Settings& settings) {
    if (active.empty())
        return DisplayNvs{}.save(settings);
    auto doc = Json::parse(active);
    doc["display"].update(sim::displaySettings(settings));
    auto record = doc.dump();
    if (!commit(record))
        return false;
    active.swap(record);
    return true;
}

bool WheelStore::saveShortcuts(const page_config::Shortcuts& shortcuts) {
    if (!healthy)
        return false;
    try {
        // The on-dial editor only offers targets from the validated room. Rebuilding
        // the entire scene graph here overflows the LVGL task's stack.
        auto doc = current(active);
        auto& entries = doc.at("pages")["shortcuts"];
        entries = page_config::writeShortcuts(shortcuts);
        page_config::readShortcuts(entries, sim::sceneIds(doc.at("scenes")));
        wheel_files::render(doc); // The edited file must still fit on the USB drive.
        auto record = proposedRecord(doc, setup);
        if (!commit(record))
            return false;
        active.swap(record);
        return true;
    } catch (const std::exception&) {
        return false;
    }
}

std::string WheelStore::settingsJson(std::string_view section, wheel_files::ButtonDevices devices) const {
    auto wheel = current(active);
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
        const auto saved = current(active);
        auto edited = wheel_files::withSection(saved, section, input);
        if (!wheel_files::changes(saved, edited).empty())
            proposal = proposedRecord(edited, setup);
        return true;
    } catch (const std::exception&) {
        return false;
    }
}

wheel_files::Files WheelStore::files(bool templates) const {
    if (templates)
        return wheel_files::render(sim::factorySettings(), true);
    return wheel_files::render(current(active));
}

Json WheelStore::handsets() const {
    return current(active).value("remotes", Json::object());
}

std::string WheelStore::review(const wheel_files::Files& input, const setup_layout::Layout& next,
                               std::string& proposal, bool artworkChanged) const {
    auto candidate = wheel_files::read(input);
    auto changed = wheel_files::changes(current(active), candidate);
    if (artworkChanged)
        changed += changed.empty() ? "remotes" : ", remotes";
    if (!std::equal(setup.begin(), setup.end(), next.begin(), setup_layout::same))
        changed += changed.empty() ? "setup" : ", setup";
    if (!changed.empty())
        proposal = proposedRecord(candidate, next);
    return changed;
}
} // namespace trial
