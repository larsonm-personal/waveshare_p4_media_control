#include "picker_menu.h"
#include "picker.h"
#include "core/builder.hpp"
#include <fstream>
#include <nlohmann/json.hpp>
#include <stdexcept>
#include <utility>

namespace sim {
namespace {
using irpicker::Picker;
class PickerMenu final : public RemoteMenu {
public:
    explicit PickerMenu(irpicker::Database db) : picker(std::move(db)) { refresh(0); }
    void scroll(int rows) override { window.scroll(rows); }

    void open(puck::Key key) override {
        const auto at = window.first + static_cast<int>(key) - static_cast<int>(puck::Key::row1);
        if (at < 0 || at >= window.count)
            return;
        const auto action = picker.rows()[at].action;
        if (!picker.choose(at)) {
            // Refresh updates the same page, without adding a Back step.
            if (action == Picker::Action::refresh)
                refresh(window.first);
            return;
        }
        if (action == Picker::Action::restart)
            offsets.clear();
        else
            offsets.push_back(window.first);
        refresh(0);
    }

    bool back() override {
        if (!picker.back())
            return false;
        refresh(offsets.back());
        offsets.pop_back();
        return true;
    }

    void show(puck::Face& face) const override {
        face.menu.title = picker.title();
        face.list = window;
        for (int i = 0; i < puck::ListWindow::visible && window.first + i < window.count; ++i) {
            const auto& row = picker.rows()[window.first + i];
            face.menu.rows[i] = {row.title, row.note, row.action != Picker::Action::none};
        }
    }

private:
    void refresh(int first) {
        window = {0, static_cast<int>(picker.rows().size())};
        window.scroll(first);
    }
    Picker picker;
    puck::ListWindow window;
    std::vector<int> offsets;
};

std::vector<irpicker::Capture> savedPresses(const std::filesystem::path& path) {
    std::ifstream stream(path);
    if (!stream)
        throw std::runtime_error("Cannot open the saved IR library.");
    const auto data = nlohmann::ordered_json::parse(stream);
    if (data.at("version") != 1 || !data.at("commands").is_object())
        throw std::runtime_error("Expected a version 1 IR command library.");
    std::vector<irpicker::Capture> presses;
    for (const auto& [name, entry] : data.at("commands").items()) {
        // Catalog imports are hypotheses, not observations from a handset.
        if (entry.contains("origin"))
            continue;
        irpicker::Capture press{name, {}};
        for (const auto& t : entry.at("timings_us")) {
            const auto value = t.get<int64_t>();
            const bool mark = press.timings.size() % 2 == 0;
            if (!t.is_number_integer() || value < -100000 || value > 100000 ||
                (mark ? value <= 0 : value >= 0))
                throw std::runtime_error("Expected alternating IR marks and spaces.");
            press.timings.push_back(static_cast<uint32_t>(mark ? value : -value));
        }
        if (press.timings.size() % 2 == 0 && !press.timings.empty())
            press.timings.pop_back();
        if (press.timings.size() >= 3)
            presses.push_back(std::move(press));
    }
    return presses;
}
} // namespace

std::unique_ptr<RemoteMenu> guidedRemotes(const std::filesystem::path& database,
                                          const std::filesystem::path& library) {
    if (database.empty())
        return std::make_unique<PickerMenu>(irpicker::example());
    irpicker::Database db;
    if (database.extension() == ".bin") {
        std::string error;
        if (!db.index.load(database.string(), error))
            throw std::runtime_error(error);
        if (db.index.builderRev != bh::kBuilderRev)
            throw std::runtime_error("Rebuild this index with puck_ir_index.");
    } else {
        bh::BuildReport report;
        if (!bh::buildIndex(database.string(), db.index, report))
            throw std::runtime_error(report.error);
    }
    if (!library.empty()) {
        db.readCaptures = [library] { return savedPresses(library); };
        db.captures = db.readCaptures();
    }
    return std::make_unique<PickerMenu>(std::move(db));
}
} // namespace sim
