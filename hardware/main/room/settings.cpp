#include "settings.h"
#include <account_files.h>
#include "usb/handsets.h"
#include <remote_store.h>
#include <scene_config.h>
#include <esp_random.h>
#include <nlohmann/json.hpp>
#include "usb/volume.h"
#include <cstdio>

namespace live_room {
namespace {
using namespace maintenance::drive;
std::string profileId(const std::string& role, const Json& choice) {
    return role + "/" + choice.at("profile").get<std::string>() + "@" + choice.at("revision").dump();
}
Files publicFiles(const Json& wheel, bool templates) {
    auto exported = wheel_files::render(wheel, templates);
    Files result;
    for (size_t i = 0; i < exported.size(); ++i) {
        const auto& file = wheel_files::pairs[i];
        result[templates ? file.example : file.live] = std::move(exported[i]);
    }
    return result;
}
} // namespace
void Settings::publish(const Files& files) {
    Files changes;
    for (const auto& [name, value] : files) {
        auto old = media.files.find(name);
        if (old == media.files.end() || old->second != value)
            changes[name] = value;
    }
    if (!media.publish(changes))
        throw std::runtime_error("Cannot update USB settings");
}
void Settings::stock(bool reset) {
    Files files = publicFiles(sim::factorySettings(), true);
    factoryHandsets([&](const std::string& id, std::string profile, std::string svg) {
        const auto root = "remotes/" + id + "/";
        // Keep incomplete user edits intact. A missing half is an error.
        const auto map = media.files.find(root + "profile.jsonc");
        const auto face = media.files.find(root + "face.svg");
        if (reset || (map == media.files.end() && face == media.files.end())) {
            files[root + "profile.jsonc"] = std::move(profile);
            files[root + "face.svg"] = std::move(svg);
        } else if (map == media.files.end() || face == media.files.end() || map->second != profile ||
                   face->second != svg) {
            // Only firmware knows which edited pairs it can supply on a fresh mount.
            std::printf("USB repair %s\n", id.c_str());
        }
    });
    publish(files);
}
std::string Settings::prepare(const Json& selected, const Files& replacements) const {
    const auto source = [&](const std::string& path) -> const std::string& {
        const auto item = replacements.find(path);
        return item == replacements.end() ? media.files.at(path) : item->second;
    };
    remote_store::Records records;
    bool rebuild = storage.handsetBank() < 0;
    for (size_t i = 0; i < records.size(); ++i) {
        const std::string role(remote_store::roles[i]);
        if (!selected.contains(role))
            continue;
        const auto& choice = selected.at(role);
        const auto path = "remotes/" + choice.at("profile").get<std::string>() + "/";
        const auto& profile = source(path + "profile.jsonc");
        const auto& svg = source(path + "face.svg");
        if (const auto* issue = compileHandset(role, choice, profile, svg, records[i]))
            throw std::runtime_error(issue);
        if (!rebuild)
            try {
                rebuild = remote_store::record(role, storage.handsetBank()) != records[i];
            } catch (const std::exception&) {
                rebuild = true;
            }
    }
    return rebuild ? remote_store::pack(records) : std::string{};
}
void Settings::select(Json candidate, bool review, const Files& replacements) {
    const bool remotes = review || candidate.at("remotes") != wheel.at("remotes");
    const auto pack = remotes ? prepare(candidate.at("remotes"), replacements) : std::string{};
    // Review the whole selection before replacing even one edited file.
    if (!replacements.empty()) {
        if (media.reviewOnEject) {
            Volume drive;
            if (!drive.mount())
                throw std::runtime_error("Drive unavailable");
            for (const auto& [path, bytes] : replacements) {
                if (!path.ends_with("/profile.jsonc"))
                    continue;
                const auto id = path.substr(8, path.rfind('/') - 8);
                if (!publishHandsets(drive.handle, HandsetFiles::restoreStock, id))
                    throw std::runtime_error("Cannot restore handset");
            }
        }
        publish(replacements);
    }
    if (candidate != wheel || !pack.empty()) {
        auto record = candidate;
        setup_layout::store(record, storage.setupPages());
        if (!storage.commit(record.dump(), pack))
            throw std::runtime_error("Cannot save settings");
        storage.boot();
        Media::sync();
        wheel = std::move(candidate);
    }
    if (remotes) {
        remote_store::useBank(storage.handsetBank());
        recollect();
    }
}
void Settings::recollect() {
    views = Json::object();
    history = saved.get("views");
    for (const auto& [role, choice] : wheel.at("remotes").items()) {
        auto it = history.find(profileId(role, choice));
        if (it != history.end())
            views[role] = *it;
    }
    changed();
}
void Settings::changed() {
    revision = std::to_string(esp_random());
}
bool Settings::open() {
    if (!media.mount() || !saved.open())
        return false;
    storage.boot();
    wheel = storage.document();
    try {
        stock(false);
        auto sources = storage.files(false);
        for (size_t i = 0; i < sources.size(); ++i) {
            const auto it = media.files.find(wheel_files::pairs[i].live);
            if (it != media.files.end())
                sources[i] = it->second;
        }
        // USB on the board is reviewed on eject. Only consume the saved
        // bank there, even if the host disconnected with unfinished edits.
        if (media.reviewOnEject && storage.handsetBank() >= 0) {
            remote_store::useBank(storage.handsetBank());
            recollect();
        } else
            select(wheel_files::read(sources), true);
        Files missing;
        for (const auto& [name, value] : publicFiles(wheel, false))
            if (!media.files.contains(name))
                missing[name] = value;
        publish(missing);
    } catch (const std::exception& e) {
        // Never replace a failed edit with defaults. Keep the approved wheel and bank.
        warning = "Check the edited files. Using saved settings.";
        std::puts("OUTPUT USB settings rejected. Keeping the saved wheel.");
        remote_store::useBank(storage.handsetBank());
        recollect();
    }
    return true;
}
void Settings::apply(Json edited, const Files& replacements) {
    auto checked = wheel_files::read(wheel_files::render(edited));
    if (checked == wheel && replacements.empty())
        return;
    const auto before = publicFiles(wheel, false);
    auto after = publicFiles(checked, false);
    std::erase_if(after, [&](const auto& pair) { return before.at(pair.first) == pair.second; });
    select(std::move(checked), !replacements.empty(), replacements);
    publish(after);
}
void Settings::assistantFiles(bool replace) {
    namespace ha = ha_enrollment;
    Files files{{ha::example, ha::render(roles(), true)}};
    if (replace || !media.files.contains(ha::live))
        files[ha::live] = ha::render(roles(), false);
    if (replace || !media.files.contains(ha::tokenFile))
        files[ha::tokenFile] = ha::tokenTemplate();
    publish(files);
}
void Settings::restore() {
    // On physical flash the journal survives a power loss during reset.
    if (media.reviewOnEject && !storage.clear())
        throw std::runtime_error("Unable to start reset");
    stock(true);
    select(sim::factorySettings(), true);
    publish(publicFiles(wheel, false));
    warning.clear();
}

void Settings::remember(const std::string& role, const Json& view) {
    if (!view.is_object() || view.size() != 3 || !wheel.at("remotes").contains(role))
        throw std::invalid_argument("Unknown remote");
    for (auto name : {"x", "y", "scale"}) {
        const double value = view.at(name).get<double>();
        const double base = *name == 's' ? 1 : 0;
        if (value < base || value > base + 1)
            throw std::invalid_argument("Invalid zoom or position");
    }
    if (views.contains(role) && views.at(role) == view)
        return;
    views[role] = view;
    history[profileId(role, wheel.at("remotes").at(role))] = view;
    dirty = true;
}
void Settings::flush() {
    if (dirty && saved.save("views", history)) {
        dirty = false;
        Media::sync();
    }
}
Json Settings::handsets() const {
    auto installed = Json::array();
    if (storage.handsetBank() >= 0)
        for (const auto& item : wheel.at("remotes").items())
            installed.push_back(item.key());
    return {{"roles", installed}, {"revision", revision}, {"views", views}};
}
} // namespace live_room
