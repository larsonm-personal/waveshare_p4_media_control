// The PC owns the filesystem. Use the firmware's document code for JSONC,
// validation, factory defaults and the text written back after a menu change.
#include <account_document.h>
#include <scene_config.h>
#include <setup_layout.h>
#include <switch_config.h>
#include <switch_links.h>
#include <wheel_files.h>
#include <iostream>
#include <sstream>

namespace {
using Json = nlohmann::json;
namespace ha = ha_enrollment;

Json accountFile(const Json& files, const Json& saved, const sim::Config& config, bool& refreshRoles) {
    Json account = saved;
    if (files.contains(ha::live)) {
        const auto& text = files.at(ha::live).get_ref<const std::string&>();
        if (text.size() > wheel_files::maxFile)
            throw std::runtime_error("HA size");
        std::istringstream input(text);
        account = switch_plan::readDocument(input, true);
        if (!account.at("origin").is_string())
            throw std::runtime_error("HA origin");
        const auto& links = account.at("switches");
        refreshRoles = links.size() != config.switches.size();
        for (const auto& role : config.switches)
            if (!links.contains(role.id))
                refreshRoles = true;
        for (const auto& [role, label] : config.lighting)
            if (!account.contains("lighting_scenes") || !account.at("lighting_scenes").contains(role))
                refreshRoles = true;
    }
    auto origin = account.at("origin");
    account.erase("origin");
    ha::checkAssignments(config, account);
    if (origin == "" && (!account.at("switches").empty() ||
                         (account.contains("lighting_scenes") && !account.at("lighting_scenes").empty())))
        throw std::runtime_error("HA assignments");
    account["origin"] = std::move(origin);
    return account;
}

Json convert(const Json& request) {
    const auto& factory = sim::factorySettings();
    const auto& files = request.at("live");
    auto initial = request.value("seed", factory);
    // Old PC room.json omitted the USB startup fields. Restore the compiled
    // defaults when that scene still exists. Otherwise use the first tile.
    if (!initial.contains("demo")) {
        for (const auto& scene : initial.at("scenes"))
            if (scene.at("id") == factory.at("demo").at("initial_scene"))
                initial["demo"] = factory.at("demo");
    }
    if (request.contains("seed"))
        initial = sim::sceneSettings(initial);
    auto values = wheel_files::render(initial);
    for (size_t i = 0; i < values.size(); ++i) {
        const auto name = wheel_files::pairs[i].live;
        if (files.contains(name))
            values[i] = files.at(name).get<std::string>();
    }

    auto wheel = wheel_files::read(values);
    const auto config = sim::parseWheel(wheel);
    const auto templates = wheel_files::render(factory, true);
    const auto current = wheel_files::render(wheel);
    Json documents;
    for (size_t i = 0; i < values.size(); ++i) {
        const auto& pair = wheel_files::pairs[i];
        documents[pair.example] = templates[i];
        documents[pair.live] = current[i];
    }

    // The live room does not mount the setup panel. Keep its local files
    // separate from the editable dial and out of Webmin's page bindings.
    auto setup = setup_layout::factory;
    for (auto& page : setup) {
        documents[page.example] = setup_layout::render(page, true);
        if (files.contains(page.live)) {
            const auto& text = files.at(page.live).get_ref<const std::string&>();
            if (text.size() > wheel_files::maxFile)
                throw setup_layout::InvalidPage(page.live);
            setup_layout::read(page, text);
        }
        documents[page.live] = setup_layout::render(page, false);
    }
    setup_layout::validate(setup);

    Json account;
    bool refreshRoles = false;
    try {
        account = accountFile(files, request.at("account"), config, refreshRoles);
    } catch (const std::exception&) {
        return {{"invalid", ha::live}};
    }
    Json accessories = Json::array();
    auto complete = account;
    for (const auto& role : config.switches) {
        if (!role.guarded)
            accessories.push_back(role.id);
        if (!complete["switches"].contains(role.id))
            complete["switches"][role.id] = {{"entity_id", ""}};
    }
    for (const auto& [role, label] : config.lighting)
        if (!complete["lighting_scenes"].contains(role))
            complete["lighting_scenes"][role] = {{"entity_id", ""}};
    documents[ha::live] = ha::renderDocument(complete, false);
    complete["origin"] = "";
    for (auto& link : complete["switches"])
        link["entity_id"] = "";
    if (complete.contains("lighting_scenes"))
        for (auto& link : complete["lighting_scenes"])
            link["entity_id"] = "";
    documents[ha::example] = ha::renderDocument(complete, true);
    // The Denon source comparison needs the same resolved inputs as a tile tap.
    Json routes = Json::array();
    for (size_t i = 1; i < config.targets.size(); ++i) {
        const auto& scene = config.targets[i];
        auto& route = routes.emplace_back(Json{{"label", scene.label}});
        if (!scene.equipment.input.empty())
            route["input"] = scene.equipment.input;
    }
    return {{"wheel", std::move(wheel)},     {"routes", std::move(routes)},
            {"account", std::move(account)}, {"accessories", std::move(accessories)},
            {"lighting", config.lighting},   {"files", std::move(documents)},
            {"refresh_roles", refreshRoles}};
}
} // namespace

int main() try {
    Json request;
    std::cin >> request;
    std::cout << convert(request).dump(-1, ' ', true) << '\n';
    return 0;
} catch (const setup_layout::InvalidPage& error) {
    std::cout << Json{{"invalid", error.file}}.dump() << '\n';
    return 0;
} catch (const wheel_files::InvalidJson& error) {
    std::cout << Json{{"invalid", error.file}}.dump() << '\n';
    return 0;
} catch (const std::exception&) {
    // A parse exception can quote a private piece of the file.
    return 1;
}
