#include "settings.h"
#include "timing.h"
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
    const bool modified = candidate != wheel || !pack.empty();
    if (modified) {
        const auto proposal = [&] {
            auto record = candidate;
            setup_layout::store(record, storage.setupPages());
            return record.dump();
        }();
        const auto approval = storage.reviewKey(proposal, pack);
        if (approval.empty())
            throw std::runtime_error("Settings changed");
        timing::Span commit("commit");
        if (!storage.commit(proposal, pack, approval))
            throw std::runtime_error("Cannot save settings");
        commit.finish();
        timing::Span reload("reload");
        storage.boot();
        if (!storage.valid() || storage.recovered() || storage.document() != candidate)
            throw std::runtime_error("Cannot reload selected settings");
        wheel = std::move(candidate);
        if (!remotes)
            ++generation;
    }
    if (remotes) {
        remote_store::useBank(storage.handsetBank());
        recollect();
    }
    // Repair selected public copies only after the approved bank and
    // settings are readable. A USB error must not cause a second commit.
    try {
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
    } catch (const std::exception&) {
        if (!modified)
            throw;
        warning = "Settings saved. Check the edited handset files on USB.";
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
    ++generation;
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
        if (!storage.valid() || storage.recovered()) {
            // Leave the failed edit untouched until a new, explicit review.
            warning = storage.recovered() ? "Handset storage damaged. Using the previous approved settings."
                                          : "Check handset storage. Confirm a stock restore on the puck.";
            remote_store::useBank(storage.handsetBank());
            recollect();
        } else if (media.reviewOnEject && storage.handsetBank() >= 0) {
            remote_store::useBank(storage.handsetBank());
            recollect();
        } else {
            select(wheel_files::read(sources), true);
            Media::sync();
        }
        Files missing;
        for (const auto& [name, value] : publicFiles(wheel, false))
            if (!media.files.contains(name))
                missing[name] = value;
        if (!media.publish(missing) && warning.empty())
            warning = "Using saved settings. Check USB space and reconnect.";
    } catch (const std::exception& e) {
        // Never replace a failed edit with defaults. Keep the approved wheel and bank.
        warning = "Check the edited files. Using saved settings.";
        std::puts("OUTPUT USB settings rejected. Keeping the saved wheel.");
        remote_store::useBank(storage.handsetBank());
        recollect();
    }
    return true;
}
Settings::Edit Settings::validate(const Json& base, Json edited) {
    timing::Span check("encodeWheel");
    return Edit(base, std::move(edited));
}
void Settings::apply(Json edited, const Files& replacements) {
    install(validate(wheel, std::move(edited)), replacements);
}
void Settings::install(Edit edit, const Files& replacements) {
    if (!edit.matches(wheel))
        throw std::runtime_error("Settings changed");
    if (edit.value() == wheel && replacements.empty())
        return;
    if (replacements.empty() && !edit.reload() && storage.handsetBank() >= 0 && !storage.recovered()) {
        timing::Span commit("editCommit");
        if (!storage.saveEdit(edit))
            throw std::runtime_error("Cannot save settings");
        wheel = std::move(edit).take();
        ++generation;
    } else {
        select(std::move(edit).take(), !replacements.empty(), replacements);
    }
    timing::Span sync("writeFiles");
    // Activation has already succeeded. The public copy can be retried.
    // Snapshot the virtual partitions only after the write or its receipt.
    if (!media.publish(edit.files()))
        warning = "Settings saved. Check USB space and reconnect.";
    Media::sync();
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
    if (!storage.resetStock())
        throw std::runtime_error("Cannot reset settings");
    storage.boot();
    if (!storage.valid() || storage.recovered())
        throw std::runtime_error("Cannot reload defaults");
    wheel = storage.document();
    remote_store::useBank(storage.handsetBank());
    recollect();
    stock(true);
    warning.clear();
    if (!media.publish(publicFiles(wheel, false)))
        warning = "Defaults restored. Check USB space and reconnect.";
    Media::sync();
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
