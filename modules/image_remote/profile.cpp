#include "image_remote.h"
#include "geometry.h"
#include "schema.h"
#include <algorithm>
#include <set>
#include <utility>

namespace image_remote {
namespace {
using namespace schema;

Button readButton(const Json& obj, Device target, const Image& image) {
    fields(obj, {"id", "label", "polygon", "action", "unavailable"});
    Button b;
    b.id = identifier(text(obj, "id"));
    b.label = text(obj, "label");
    const auto& points = obj.at("polygon");
    require(points.is_array() && points.size() >= 3 && points.size() <= 64,
            "Expected 3 to 64 vertices for " + b.id);
    for (const auto& p : points) {
        require(p.is_array() && p.size() == 2, "Expected an x,y pair for " + b.id);
        b.polygon.push_back({integer(p[0], 0, image.width), integer(p[1], 0, image.height)});
    }
    readBinding(obj, target, b);
    return b;
}

Image readImage(const Json& obj) {
    fields(obj, {"file", "width", "height", "sha256", "source", "reference"});
    Image image{text(obj, "file"), integer(obj.at("width"), 1, 8192), integer(obj.at("height"), 1, 8192),
                text(obj, "sha256")};
    require(image.file == "face.svg", "Expected a local face.svg");
    require(image.sha256.size() == 64 && image.sha256.find_first_not_of("0123456789abcdef") == string::npos,
            "Invalid image digest");
    text(obj, "source");
    if (obj.contains("reference"))
        text(obj, "reference");
    return image;
}
} // namespace

Json readDocument(std::istream& input) {
    std::vector<std::set<string>> keys;
    using Event = Json::parse_event_t;
    return Json::parse(
        input,
        [&](int depth, Event event, Json& value) {
            require(depth <= 10, "Remote document too deep");
            if (event == Event::object_start)
                keys.emplace_back();
            if (event == Event::key)
                require(keys.back().insert(value.get<string>()).second, "Duplicate remote field");
            if (event == Event::object_end)
                keys.pop_back();
            return true;
        },
        true, true);
}

Profile parse(const Json& doc) {
    fields(doc, {"version", "id", "name", "device", "revision", "image", "buttons"});
    integer(doc.at("version"), 1, 1);
    Profile profile{identifier(text(doc, "id")), integer(doc.at("revision"), 1, 65535),
                    device(text(doc, "device")), text(doc, "name"),
                    readImage(doc.at("image")),  {}};
    const auto& buttons = doc.at("buttons");
    require(buttons.is_array() && !buttons.empty() && buttons.size() <= 128,
            "Expected 1 to 128 remote buttons");
    std::set<string> ids;
    for (const auto& obj : buttons) {
        auto button = readButton(obj, profile.device, profile.image);
        require(ids.insert(button.id).second, "Duplicate button: " + button.id);
        profile.buttons.push_back(std::move(button));
    }
    validatePolygons(profile.buttons);
    return profile;
}

void bindSelection(Json& doc, const std::string& role, const Json& choice) {
    const auto profile = parse(doc);
    require(doc.at("device") == role && choice.at("profile") == profile.id &&
                choice.at("revision") == profile.revision,
            "Wrong handset or revision for " + role);
    auto& buttons = doc.at("buttons");
    const auto find = [&](const std::string& id) -> Json& {
        const auto it =
            std::find_if(buttons.begin(), buttons.end(), [&](const Json& b) { return b.at("id") == id; });
        require(it != buttons.end(), "Unknown button " + id + " on " + profile.id);
        return *it;
    };
    if (choice.contains("ir"))
        for (const auto& entry : choice.at("ir").at("commands").items())
            find(entry.key());
    if (choice.contains("overrides")) {
        for (const auto& [id, binding] : choice.at("overrides").items()) {
            auto& button = find(id);
            button.erase("action");
            button.erase("unavailable");
            button.update(binding);
        }
    }
}
} // namespace image_remote
