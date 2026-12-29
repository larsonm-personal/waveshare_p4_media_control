#include "dial_vectors.h"
#include <scenes/scene_tiles.h>
#include <ui/presenter.h>
#include <puck_documents.hpp>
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
    auto scratch = std::make_unique<abi::Session>();
    ui::Presenter plan(*scratch);
    plan.record(face);
    plan.prepareViewer();
    return drawCommands(plan);
}
} // namespace

nlohmann::json drawCommands(const ui::Presenter& plan) {
    Commands out;
    plan.replay(out);
    return std::move(out.items);
}

std::string liveVectors(const Face& current) {
    return frame(current).dump(-1, ' ', true);
}

nlohmann::json previewCommands(const Face& current, const HomePreview& preview,
                               const sim::DialDefaults* draft, const MeasurePage& measure,
                               const HandsetPage& handsets) {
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
    // One scoped controller and a synthetic, fixed sample time for the
    // whole draft. The visible device cannot receive an event through it.
    abi::Documents documents;
    ui::Presenter draftView(documents.session());
    std::vector<std::string> homes;
    for (const auto& [id, unused] : preview.actions.byScene)
        homes.push_back(id);
    const auto jobs = documents.preview(homes, face->list.count, bool(handsets), preview.base, preview.base);
    const auto project = [&](const Face& snapshot) {
        const auto fit = [&] {
            draftView.record(snapshot);
            draftView.prepareViewer();
        };
        if (measure)
            measure(fit);
        else
            fit();
        return drawCommands(draftView);
    };
    Json result;
    const auto base = face->pages.home;
    sim::IrPreview ir;
    sim::Buttons buttons;
    for (const auto& job : jobs) {
        const Face* snapshot = face.get();
        std::string title = documents.title(job);
        switch (job.kind) {
        case PK_JOB_HOME: {
            const auto id = job.source ? homes.at(job.source - 1) : std::string{};
            if (job.source)
                title += " / " + id;
            face->view = View::home;
            buttons.bindHome(*face, ir, base, preview.actions, id, preview.live);
            buttons.show(*face, preview.state, preview.feedback, preview.now);
            break;
        }
        case PK_JOB_FAVORITES:
            face->view = View::favorites;
            buttons.show(*face, preview.state, preview.feedback, preview.now);
            break;
        case PK_JOB_SCENES:
            face->view = View::scenes;
            break;
        case PK_JOB_KEYPAD:
            face->view = View::keypad;
            break;
        case PK_JOB_SETTINGS:
            face->view = View::settings;
            face->list = {int(job.ordinal), face->list.count};
            break;
        case PK_JOB_NETWORK:
            if (!face->network)
                face->network.emplace();
            face->view = View::network;
            break;
        case PK_JOB_HANDSETS:
        case PK_JOB_VIEWER:
            snapshot = &handsets(job.kind == PK_JOB_VIEWER);
            break;
        default:
            throw std::logic_error("Unknown preview job");
        }
        // Materialize a self-contained command list before the next frame.
        auto& group = result[title];
        if (group.size() != job.ordinal)
            throw std::logic_error("Unexpected preview ordinal");
        group.push_back(project(*snapshot));
    }
    return result;
}

std::string dialVectors(const Face& current, const HomePreview& preview, const sim::DialDefaults* draft) {
    return previewCommands(current, preview, draft).dump(-1, ' ', true);
}
} // namespace puck
