#pragma once
#include <puck_session.hpp>
#include <algorithm>
#include <cmath>
#include <limits>
#include <set>

// Included only by the differential build of the independent profile tests.
namespace regions_check {
using namespace image_remote;
using Json = nlohmann::json;
inline unsigned layouts{}, samples{}, outlines{}, rejected{}, stock{};
inline void require(bool ok, const char* message) {
    if (!ok)
        throw std::runtime_error(message);
}

inline void bad(const Json& doc) {
    Profile raw;
    raw.image = {"bad.svg", 100, 100, {}};
    for (const auto& object : doc.at("buttons")) {
        Button b;
        for (const auto& p : object.at("polygon")) {
            // The document layer rejects fractions before producing integer vertices.
            if (!p.at(0).is_number_integer() || !p.at(1).is_number_integer())
                return;
            b.polygon.push_back({p.at(0).get<int>(), p.at(1).get<int>()});
        }
        raw.buttons.push_back(std::move(b));
    }
    puck::abi::Session session;
    try {
        puck::abi::PreparedRegions regions(session, raw);
    } catch (const std::invalid_argument&) {
        ++rejected;
        return;
    }
    throw std::runtime_error("Rust accepted an ambiguous native profile");
}

inline void compare(const Profile& profile) {
    puck::abi::Session session;
    puck::abi::PreparedRegions regions(session, profile);
    const auto& b = regions.area();
    const auto ref = profile.buttonArea();
    require(b.left == ref.left && b.top == ref.top && b.right == ref.right && b.bottom == ref.bottom &&
                b.smallest == ref.smallestSpan,
            "Prepared bounds changed");
    auto point = [&](double x, double y) {
        const auto* native = profile.hit(x, y);
        const auto id = regions.hit(session, x, y);
        if (native != (id ? &profile.buttons.at(id - 1) : nullptr))
            throw std::runtime_error(profile.id + " tap changed at " + std::to_string(x) + "," +
                                     std::to_string(y));
        ++samples;
    };
    std::array<PkPoint, puck::abi::PreparedRegions::maxVertices> out{};
    unsigned slot = 0;
    for (const auto& key : profile.buttons) {
        ++slot;
        double x = 0, y = 0;
        for (const auto& p : key.polygon) {
            point(p.x, p.y);
            x += p.x;
            y += p.y;
        }
        const double n = static_cast<double>(key.polygon.size());
        point(x / n, y / n);
        const auto& p = key.polygon.front();
        const auto& q = key.polygon.at(1);
        point((p.x + q.x) * 0.5, (p.y + q.y) * 0.5);
        point(p.x + 0.125, p.y + 0.375);
        for (const int width : {466, 699, 932}) {
            const auto count = regions.project(session, slot, {-173, -2134}, profile.image.width, width, out);
            require(count == key.polygon.size(), "Partial outline");
            const double ratio = double(width) / profile.image.width;
            for (size_t i = 0; i < count; ++i) {
                const auto v = key.polygon[i];
                require(out[i].x == -173 + std::lround(v.x * ratio) &&
                            out[i].y == -2134 + std::lround(v.y * ratio),
                        "Projected point changed");
            }
            ++outlines;
        }
    }
    for (int i = 0; i < 50; ++i)
        point(((i * 461) % 53) * profile.image.width / 53., ((i * 83) % 59) * profile.image.height / 59.);
    require(!regions.hit(session, std::numeric_limits<double>::infinity(), 0.), "Nonfinite tap");
    out[0] = {-1, -1};
    require(!regions.project(session, 1, {INT32_MAX, INT32_MAX}, profile.image.width, 932, out) &&
                out[0].x == -1 && out[0].y == -1,
            "Overflow changed output");
    ++layouts;
}

inline void stock_cases(const Json& doc, const std::string& svg) {
    const std::vector<std::string> tags = {
        "app_shortcut", "numeric_keypad", "color_key",    "secondary_device", "voice",        "handset_only",
        "multi_zone",   "preset",         "broadcast_tv", "sound_mode",       "disc_specific"};
    std::vector<Json> sets = {Json::array(),
                              {"app_shortcut", "numeric_keypad", "voice"},
                              {"handset_only", "secondary_device", "multi_zone", "sound_mode"},
                              tags};
    for (const auto& tag : tags)
        sets.push_back({tag});
    ++stock;
    compare(parse(doc));
    for (const auto& hide : sets) {
        std::vector<std::string> visible;
        for (const auto& key : doc.at("buttons")) {
            const auto has = key.value("tags", std::vector<std::string>{});
            if (std::none_of(has.begin(), has.end(), [&](const auto& tag) {
                    return std::find(hide.begin(), hide.end(), tag) != hide.end();
                }))
                visible.push_back(key.at("id").get<std::string>());
        }
        auto copy = doc;
        auto drawing = svg;
        bool failed = false;
        try {
            prepareArtwork(copy, drawing, hide);
        } catch (const std::exception&) {
            failed = true;
        }
        require(failed == visible.empty(), "Visibility mismatch");
        if (failed)
            continue;
        const auto filtered = parse(copy);
        require(filtered.buttons.size() == visible.size(), "Wrong button count after fitting");
        for (size_t i = 0; i < visible.size(); ++i)
            require(filtered.buttons.at(i).id == visible.at(i), "Changed stable key ID");
        const auto& image = filtered.image;
        const auto view =
            "viewBox=\"0 0 " + std::to_string(image.width) + " " + std::to_string(image.height) + "\"";
        require(drawing.find(view) != std::string::npos, "SVG and layout disagree");
        const auto original = drawing;
        const auto prepared = copy;
        require(!prepareArtwork(copy, drawing, hide) && original == drawing && prepared == copy,
                "Reapplying the current filter changed the face or footer");
        compare(filtered);
    }
}

inline void finish() {
    require(stock == 6 && rejected >= 10, "Incomplete profile corpus");
    std::cout << stock << " stock pairs, " << layouts << " layouts, " << samples << " hits, " << outlines
              << " projected outlines, " << rejected << " rejections\n";
}
} // namespace regions_check
