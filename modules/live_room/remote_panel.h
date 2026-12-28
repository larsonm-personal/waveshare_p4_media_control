#pragma once
#include <ui/pages.h>
#include <image_remote.h>
#include <cmath>
#include <functional>
#include <nlohmann/json.hpp>
#include <optional>
#include <string_view>

namespace live_room {
// Only the display adapter needs to know how the SVG is stored or rendered.
struct Handset {
    image_remote::Profile profile;
    std::function<void(lv_layer_t*, int, int, float)> draw;
};
using LoadHandset = std::function<Handset(std::string_view)>;

class RemotePanel final : public puck::ui::Overlay {
public:
    explicit RemotePanel(LoadHandset loader) : load(std::move(loader)) {}
    // A preview has the same layout and available roles, with no artwork loader.
    explicit RemotePanel(const puck::Face& draft);
    void previewControls();
    void configure(const nlohmann::json& choices, int buttonPixels, const puck::PageBindings& pages);
    const auto& installed() const { return available; }
    // Keep the displayed panel intact until the dial can switch the whole frame.
    void request(puck::Key key);
    void updateView(puck::Face& face, const nlohmann::json& data);
    void close(puck::Face& face);
    bool viewing() const { return selected >= 0; }
    void turn(int steps);
    void pointer(lv_event_code_t code, int x, int y) override;
    void invalidate(lv_obj_t* widget) override;
    bool viewing(std::string_view role) const { return viewing() && role == puck::handsetRoles[selected]; }
    void draw(const puck::Paint& p) const override;
    const image_remote::Profile& profile() const { return handset.profile; }
    std::optional<nlohmann::json> takePress(const nlohmann::json& data);
    void describe(nlohmann::json& result);
    void feedback(const std::string& message);

private:
    puck::ui::ViewerLayout viewer;
    puck::PageBindings::Handset controls;
    bool previewViewer = false;
    struct Position {
        int left = 0, top = 0;
        int baseWidth = 0;
        double zoom = 1;
        int width() const { return int(std::lround(baseWidth * zoom)); }
    };
    puck::ui::TapMap picker;
    puck::ui::HandsetLayout legend;
    std::array<bool, puck::handsetRoles.size()> available{};
    std::array<Position, puck::handsetRoles.size()> positions{};
    int minButtonPx = 0;
    LoadHandset load;
    Handset handset;
    image_remote::ButtonArea keys{};
    bool down = false, drag = false;
    int selected = -1;
    puck::Key requested = puck::Key::none;
    int startX = 0, startY = 0;
    Position origin;
    bool viewChanged = false;
    std::string notice;
    const image_remote::Button* highlight = nullptr;
    std::optional<std::pair<double, double>> tap;
    struct Frame {
        Position view;
        const image_remote::Button* outline = nullptr;
        std::string feedback;
    };
    std::optional<Frame> lastFrame;
    Position& position() { return positions[selected]; }
    const Position& position() const { return positions[selected]; }
    double scale() const { return double(position().width()) / profile().image.width; }
    int height() const;
    puck::PanRange panRange() const;
    void move(int x, int y);
    void zoom();
    void restore(const nlohmann::json& view);
    void pick(int index);
    void setLayout(const puck::PageBindings& pages);
    void drawPicker(const puck::Paint& p) const;
    void drawHandset(const puck::Paint& p) const;
    void drawControls(const puck::Paint& p, const std::string& title, double zoomLevel, int distance,
                      int offset) const;
    const image_remote::Button* hit(int x, int y) const;
};
} // namespace live_room
