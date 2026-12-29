#pragma once
#include <ui/pages.h>
#include <image_remote.h>
#include <puck_session.hpp>
#include <cmath>
#include <functional>
#include <memory>
#include <nlohmann/json.hpp>
#include <optional>
#include <string_view>

namespace live_room {
// Only the display adapter needs to know how the SVG is stored or rendered.
using puck::ui::DrawHandset;
struct Handset {
    image_remote::Profile profile;
    std::function<DrawHandset()> open;
    std::function<bool()> current;
    bool valid() const { return !current || current(); }
};
using LoadHandset = std::function<Handset(std::string_view)>;

struct InstalledMap {
    Handset record;
    puck::abi::PreparedRegions regions;
};

class RemotePanel final : public puck::ui::Overlay {
public:
    explicit RemotePanel(LoadHandset loader) : load(std::move(loader)) {}
    // A preview has the same layout and available roles, with no artwork loader.
    explicit RemotePanel(const puck::Face& draft);
    void previewControls();
    void configure(const nlohmann::json& choices, int buttonPixels, const puck::PageBindings& pages,
                   puck::abi::Session& session);
    const InstalledMap* installedMap(std::string_view role) const;
    const auto& installed() const { return available; }
    // Keep the displayed panel intact until the dial can switch the whole frame.
    void request(puck::Key key);
    void updateView(puck::Face& face, const nlohmann::json& data, puck::abi::Session& session);
    void process(puck::abi::Session& session);
    void close(puck::Face& face, puck::abi::Session& session);
    puck::ui::OverlayFacts facts() const override;
    const auto& marked() const { return outline; }
    bool markedKey() const { return highlight != nullptr; }
    bool viewing() const { return selected >= 0; }
    void turn(int steps, puck::abi::Session& session);
    void pointer(lv_event_code_t code, int x, int y) override;
    void invalidate(lv_obj_t* widget) override;
    bool viewing(std::string_view role) const { return viewing() && role == puck::handsetRoles[selected]; }
    int imageWidth() const override { return profile().image.width; }
    // Each successful load gets a new immutable local raster identity,
    // including a replacement with the same public profile revision.
    uint32_t imageSerial() const { return viewing() ? generation : 0; }
    const DrawHandset& drawing() const override { return drawImage; }
    const image_remote::Profile& profile() const { return catalog.at(selected)->record.profile; }
    std::optional<nlohmann::json> takePress(const nlohmann::json& data);
    void describe(nlohmann::json& result);
    void feedback(const std::string& message);

private:
    puck::ui::ViewerLayout viewer;
    puck::PageBindings::Handset controls;
    bool previewViewer = false;
    PkView view{};
    uint32_t config{};
    puck::ui::HandsetLayout legend;
    std::array<bool, puck::handsetRoles.size()> available{};
    int minButtonPx = 0;
    LoadHandset load;
    std::array<std::shared_ptr<const InstalledMap>, puck::handsetRoles.size()> catalog{};
    DrawHandset drawImage;
    uint64_t attempt{};
    uint32_t generation = 0;
    const auto& geometry() const { return catalog.at(selected)->regions; }
    struct Contact {
        lv_event_code_t code{};
        int x{}, y{};
    };
    std::array<Contact, 16> contacts{};
    size_t queued = 0;
    std::vector<puck::ui::Point> outline;
    lv_area_t damage{};
    void contact(puck::abi::Session& session, const Contact& item);
    void mark(puck::abi::Session& session, const image_remote::Button* button);
    bool down = false;
    int selected = -1;
    puck::Key requested = puck::Key::none;
    bool viewChanged = false;
    std::string notice;
    const image_remote::Button* highlight = nullptr;
    std::optional<std::pair<double, double>> tap;
    struct Frame {
        PkView view;
        const image_remote::Button* outline = nullptr;
        std::string feedback;
        lv_area_t damage;
    };
    std::optional<Frame> lastFrame;
    double zoomLevel() const;
    void apply(puck::abi::Session& session, PkViewer input);
    void restore(const nlohmann::json& saved, puck::abi::Session& session);
    bool pick(int index, puck::abi::Session& session);
    void setLayout(const puck::PageBindings& pages);
};
} // namespace live_room
