#pragma once
#include <cstdint>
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

// TV port IDs are case-sensitive. Display names are not identifiers.
bool validTvInputId(const std::string& id);

enum class Device { Receiver, Tv, Disc, Shield };
enum class Action { Unavailable, Key, TvInput, ReceiverInput, ReceiverVolume, ReceiverCompression, Infrared };

struct Button {
    std::string id;
    std::string label;
    Polygon polygon;
    Action action = Action::Unavailable;
    std::string value; // Key, input ID, compression level or reason the key is unavailable.
};

struct Image {
    std::string file;
    int width = 0;
    int height = 0;
    std::string sha256;
};

// Extents of the installed hit regions in original artwork coordinates.
struct ButtonArea {
    int left, top, right, bottom;
    int smallestSpan;
};

struct Profile {
    std::string id;
    int revision = 0;
    Device device{};
    std::string name;
    Image image{};
    std::vector<Button> buttons;

    ButtonArea buttonArea() const;

    // Image coordinates. Gaps and exact edges never select a button.
    const Button* hit(double x, double y) const;
};

// Accept JSON with comments. Throws on invalid or ambiguous layouts.
// The caller checks image dimensions and digest before presenting the pair.
nlohmann::json readDocument(std::istream& input);
Profile parse(const nlohmann::json& document);

// Project declared protocol commands onto the same checked actions used by
// the dial and the editor. Preview retains source fields for inspection.
void describeBindings(nlohmann::json& document);

// Match one validated room choice to an unfiltered profile. Resolve overrides
// only after checking the original buttons, including any hidden app keys.
// Preview retains catalog provenance. Installation keeps only resolved actions.
enum class BindingView { Install, Preview };
// For callers with an external policy, source resolution and mechanical
// assignment are separate. Pass only validated bindings to replaceBinding.
void resolveProfile(nlohmann::json& document, BindingView view);
void replaceBinding(nlohmann::json& button, const nlohmann::json& binding);
uint32_t buttonTags(const nlohmann::json& button);
void bindSelection(nlohmann::json& document, const std::string& role, const nlohmann::json& choice,
                   BindingView view = BindingView::Install);

enum class Transport { None, Api, Infrared };

struct Route {
    Transport transport = Transport::None;
    std::string value; // IR command name or a short explanation when blocked.
};

// Used for route decisions and assignment proposals, never for catalog visibility.
bool permitsIr(const Button& button);

// Decide once, before any I/O. A missing reply can never trigger a second press.
Route route(const nlohmann::json& choice, const Button& button, bool apiAvailable);

// Shared named emitter settings for handset layouts and player navigation.
void validateIr(const nlohmann::json& ir);

// Validate the room's optional remotes object without loading images or profiles.
void validateSelections(const nlohmann::json& selections);

} // namespace image_remote
