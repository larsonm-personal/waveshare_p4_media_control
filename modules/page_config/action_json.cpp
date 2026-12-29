#include "action_json.h"
#include "equipment_json.h"
#include "home_actions.h"
#include <puck_documents.hpp>
#include "ir_button.h"
#include <algorithm>
#include <array>
#include <nlohmann/json.hpp>
#include <stdexcept>

namespace page_config {
using Json = nlohmann::json;
using puck::Key;
namespace {
// Page IDs are local destinations. Player commands never enter this table.
struct Destination {
    const char* id = "";
    Key key = Key::none;
};
#include <puck_actions.inc>

// Convert only checked public values. The result uses stable scene slots,
// never command strings from the LAN or a private account.
HomeButton resolved(const Json& value, const SceneIds& ids, PkBinding result) {
    using namespace equipment_button;
    const auto i = result.operand;
    switch (result.kind) {
    case PK_BIND_KEY:
        return static_cast<Key>(i);
    case PK_BIND_SCENE:
        return SceneLink{ids.at(i), puck::sceneKeys.at(i)};
    case PK_BIND_HANDSET:
        return HandsetPress{puck::handsetRoles.at(i), value.at("button").get<std::string>()};
    default:
        break;
    }
    const auto label = value.value("label", std::string{});
    switch (result.kind) {
    case PK_BIND_SWITCH:
        return Button{Accessory{value.at("target").get<std::string>(), bool(i)}, label};
    case PK_BIND_LIGHT:
        return Button{LightingScene{value.at("target").get<std::string>()}, label};
    case PK_BIND_CHOOSE:
        return Button{ChooseCompression{}, label};
    case PK_BIND_COMPRESS:
        if (i < std::size(compressionLevels))
            return Button{compressionLevels[i].value, label};
        break;
    default:
        break;
    }
    throw std::logic_error("Unsupported binding projection");
}
} // namespace

Actions::Actions(const SceneIds& names) : ids(names), request{{"ids", names}, {"actions", Json::array()}} {
    fixed = request.dump().size();
    bytes = fixed;
}

void Actions::add(const Json& value, const std::string& path, uint32_t site, Apply use) {
    if (value.contains("ir") &&
        (site == PK_SITE_RING || site == PK_SITE_FAVORITE || site == PK_SITE_SHORTCUT)) {
        if (site != PK_SITE_RING && ir_button::embedsSignal(value))
            throw std::runtime_error("Use a public IR reference at " + path);
        use(ir_button::read(value, path));
        return;
    }
    Json row = Json::array({site, path, value});
    // A compact legal shortcut list can grow when we add diagnostic
    // paths. Split on complete rows, keeping the same scene table.
    const size_t size = row.dump().size() + 1;
    if (bytes + size > PK_LIMIT_DOCUMENT_RECORD)
        finish();
    bytes += size;
    request["actions"].push_back(std::move(row));
    consumers.push_back(std::move(use));
}
void Actions::finish() {
    if (consumers.empty())
        return;
    const auto results = puck::abi::Documents().actions(request);
    auto& rows = request.at("actions");
    for (size_t i = 0; i < results.size(); ++i)
        consumers.at(i)(resolved(rows.at(i).at(2), ids, results[i]));
    consumers.clear();
    rows.clear();
    bytes = fixed;
}

Json writeKey(Key key) {
    if (const auto i = puck::handsetSlot(key); i < puck::handsetRoles.size())
        return {{"action", "handset.open"}, {"role", puck::handsetRoles[i]}};
    const auto dest = std::find_if(destinations.begin(), destinations.end(),
                                   [key](const auto& item) { return item.key == key; });
    if (dest != destinations.end())
        return {{"action", "page.open"}, {"page", dest->id}};
    if (std::find(commands.begin(), commands.end(), key) != commands.end())
        return {{"action", actionText(key)}};
    if (const auto* text = actionText(key))
        return text;
    throw std::logic_error("Unsupported button in page definition.");
}

Json sceneAction(const std::string& id) {
    return {{"action", "scene.select"}, {"scene", id}};
}

Json writeBinding(const HomeButton& button) {
    if (const auto* ir = std::get_if<ir_button::Button>(&button))
        return ir_button::write(*ir);
    if (const auto* equipment = std::get_if<equipment_button::Button>(&button))
        return equipment_button::write(*equipment);
    if (const auto* link = std::get_if<SceneLink>(&button))
        return sceneAction(link->id);
    if (const auto* press = std::get_if<HandsetPress>(&button))
        return {{"action", "handset.press"}, {"role", press->role}, {"button", press->button}};
    return writeKey(std::get<Key>(button));
}
} // namespace page_config
