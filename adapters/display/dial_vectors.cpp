#include "dial_vectors.h"
#include <scenes/scene_tiles.h>
#include <ui/pages.h>
#include <dial_defaults.h>
#include <home/buttons.h>
#include <nlohmann/json.hpp>
#include <algorithm>
#include <memory>

namespace puck {
namespace {
using Json = nlohmann::json;

// The browser draws these primitives in order in the same square coordinate system.
struct Commands final : Drawing {
    Json items = Json::array();

    void box(int x, int y, int w, int h, int r, Ink fill, std::optional<Ink> edge) override {
        items.push_back(Json::array({"box", x, y, w, h, r, fill, edge ? int(*edge) : -1}));
    }
    void handset(int x, int y, int width, int height, const std::string& role,
                 const std::vector<ui::Point>& outline, Ink color, PanRange pan) override {
        auto points = Json::array();
        for (const auto& pt : outline)
            points.push_back({pt.x, pt.y});
        items.push_back(Json::array({"handset",
                                     x,
                                     y,
                                     width,
                                     height,
                                     role,
                                     std::move(points),
                                     color,
                                     {pan.minLeft, pan.maxLeft, pan.minTop, pan.maxTop, pan.step}}));
    }
    void thumb(int x, int y, int w, int h, int travel, Ink fill) override {
        items.push_back(Json::array({"thumb", x, y, w, h, travel, fill}));
    }
    void list(int x, int y, int w, int h, int position, int limit) override {
        items.push_back(Json::array({"list", x, y, w, h, position, limit}));
    }
    void arc(int x, int y, int r, int width, int start, int end, Ink color) override {
        items.push_back(Json::array({"arc", x, y, r, width, start, end, color}));
    }
    void text(int x, int y, int width, const std::string& line, int height, Ink color, lv_text_align_t align,
              int spacing) override {
        const int anchor = align == LV_TEXT_ALIGN_LEFT ? -1 : align == LV_TEXT_ALIGN_RIGHT ? 1 : 0;
        items.push_back(Json::array({"text", x, y, width, line, height, color, anchor, spacing}));
    }
};
Json frame(const Face& face) {
    const auto page = ui::pageFor(face);
    Commands commands;
    Paint paint{nullptr, ui::radius, ui::radius, face.settings.theme, &commands};
    paint.circle(0, 0, ui::radius, 0);
    if (page.draw)
        page.draw(paint, face, page.taps);
    return std::move(commands.items);
}
} // namespace

std::string liveVectors(const Face& current) {
    return frame(current).dump(-1, ' ', true);
}

std::string dialVectors(const Face& current, const HomePreview& preview, const sim::DialDefaults* draft) {
    // The caller owns the display lock while we measure text.
    auto face = std::make_unique<Face>(current);
    face->closeChoices();
    if (draft) {
        face->settings = draft->settings;
        face->refreshPlaybackTime();
        face->pages = draft->pages;
        // Preserve the room snapshot. Only project the draft's tiles and preset name.
        const auto& initial = draft->targets.at(draft->initial);
        const bool confirmed = std::any_of(current.sceneTiles.begin(), current.sceneTiles.end(),
                                           [](const auto& tile) { return tile.selected; });
        sim::showSceneTiles(*face, draft->targets, confirmed ? std::string_view(initial.id) : "");
        if (!face->preset.empty())
            face->preset = initial.label;
    }
    face->syncSettings();
    Json result;
    auto capture = [&](View view, const std::string& name) {
        face->view = view;
        result[name].push_back(frame(*face));
    };
    const auto base = face->pages.home;
    sim::IrPreview ir;
    sim::Buttons buttons;
    const auto home = [&](const std::string& id) {
        face->view = View::home;
        buttons.bindHome(*face, ir, base, preview.actions, id, preview.live);
        buttons.show(*face, preview.state, preview.goals, preview.now);
        result[id.empty() ? "Home" : "Home / " + id].push_back(frame(*face));
    };
    home("");
    for (const auto& item : preview.actions.byScene)
        home(item.first);
    face->view = View::favorites;
    buttons.show(*face, preview.state, preview.goals, preview.now);
    capture(View::favorites, "Favorites");
    capture(View::scenes, "Scenes");
    capture(View::keypad, "Keypad");
    for (int row = 0; row <= face->list.last(); ++row) {
        face->list = {row, face->list.count};
        capture(View::settings, "Settings");
    }
    // A build without a station sample previews the startup state. Do not
    // add unavailable features to its Settings list.
    if (!face->network)
        face->network.emplace();
    capture(View::network, "Network");
    return result.dump(-1, ' ', true);
}
} // namespace puck
