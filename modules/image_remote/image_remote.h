#pragma once
#include <iosfwd>
#include <nlohmann/json_fwd.hpp>
#include <string>
#include <vector>

namespace image_remote {

struct Point {
    int x;
    int y;
};

using Polygon = std::vector<Point>;

enum class Device { Receiver, Tv, Disc, Shield };
enum class Action { Unavailable, Key, ReceiverInput, Infrared };

struct Button {
    std::string id;
    std::string label;
    Polygon polygon;
    Action action = Action::Unavailable;
    std::string value; // Key name, input ID or explanation for an unavailable key.
};

struct Image {
    std::string file;
    int width = 0;
    int height = 0;
    std::string sha256;
};

struct Profile {
    std::string id;
    int revision = 0;
    Device device{};
    std::string name;
    Image image{};
    std::vector<Button> buttons;

    // Image coordinates. Gaps and exact edges never select a button.
    const Button* hit(double x, double y) const;
};

// Accept JSON with comments. Throws on invalid or ambiguous layouts.
// The caller checks image dimensions and digest before presenting the pair.
nlohmann::json readDocument(std::istream& input);
Profile parse(const nlohmann::json& document);

enum class Transport { None, Api, Infrared };

struct Route {
    Transport transport = Transport::None;
    std::string value; // IR command name or a short explanation when blocked.
};

// Decide once, before any I/O. A missing reply can never trigger a second press.
Route route(const nlohmann::json& choice, const Button& button, bool apiAvailable);

// Validate the room's optional remotes object without loading images or profiles.
void validateSelections(const nlohmann::json& selections);

} // namespace image_remote
