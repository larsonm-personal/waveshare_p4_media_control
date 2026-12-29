#include "setup_layout.h"
#include <puck_documents.hpp>
#include <nlohmann/json.hpp>
#include <vector>
#include <string_view>

namespace setup_layout {
namespace {
using Json = nlohmann::json;

constexpr int magnitude(int n) {
    return n < 0 ? -n : n;
}

constexpr bool fits(const Page& page, const Button& b) {
    if (b.x < -233 || b.x > 233 || b.y < -233 || b.y > 233 || b.width < 112 || b.width > 466 ||
        b.height < 44 || b.height > 466)
        return false;
    const int w = 2 * magnitude(b.x) + b.width;
    const int h = 2 * magnitude(b.y) + b.height;
    return w * w + h * h <= 466 * 466 && 2 * b.y - b.height >= 2 * page.top &&
           2 * b.y + b.height <= 2 * page.bottom && b.width >= 11 * int(std::string_view(b.label).size());
}

constexpr bool overlaps(const Button& a, const Button& b) {
    return 2 * magnitude(a.x - b.x) < a.width + b.width && 2 * magnitude(a.y - b.y) < a.height + b.height;
}

constexpr const char* invalid(const Layout& pages) {
    const Button* back = nullptr;
    const Button* install = nullptr;
    for (const auto& page : pages) {
        for (size_t i = 0; i < page.count; ++i) {
            const auto& b = page.buttons[i];
            if (!fits(page, b))
                return page.live;
            for (size_t j = 0; j < i; ++j)
                if (overlaps(b, page.buttons[j]))
                    return page.live;
            if (std::string_view(page.name) == "details" && b.action == Details)
                back = &b;
            if (std::string_view(page.name) == "review" && b.action == Approve)
                install = &b;
        }
    }
    // Another tap on Back must never approve the installation.
    return !back || !install || overlaps(*back, *install) ? pages[size_t(Id::details)].live : nullptr;
}
static_assert(!invalid(factory),
              "Invalid setup layout. Check button sizes, overlap and reserved text areas.");

Json document(const Page& page) {
    Json result = Json::array();
    for (const auto& b : page)
        result.push_back(
            {{"action", b.key}, {"label", b.label}, {"center", {b.x, b.y}}, {"size", {b.width, b.height}}});
    return result;
}

void collect(const Page& page, unsigned index, std::vector<PkSetupControl>& rows) {
    for (const auto& b : page) {
        const auto check = std::string_view(page.name) == "details" && b.action == Details  ? PK_SETUP_BACK
                           : std::string_view(page.name) == "review" && b.action == Approve ? PK_SETUP_INSTALL
                                                                                            : PK_SETUP_PLAIN;
        rows.push_back({puck::abi::token(b.key),
                        puck::abi::token(b.label),
                        {b.x, b.y, b.width, b.height},
                        page.top,
                        page.bottom,
                        index,
                        check});
    }
}
} // namespace

std::string render(const Page& page, bool locked) {
    std::string text = locked ? std::string("// Factory settings. Copy to ") + page.live + " to edit.\n"
                              : "// Local setup. Save, eject, then review on the puck.\n";
    text += "// Edit center [x, y] and size [width, height] in pixels. Keep actions and labels.\n";
    text += "// From dial center, right and down are positive. Keep buttons between y = " +
            std::to_string(page.top) + " and " + std::to_string(page.bottom) + ".\n";
    return text + document(page).dump(2) + "\n";
}

void read(Page& page, const std::string& text) {
    std::vector<PkSetupControl> rows;
    collect(page, 0, rows);
    const auto positions = puck::abi::Documents().setupPage(text, rows);
    if (!positions)
        throw InvalidPage(page.live);
    for (size_t i = 0; i < page.count; ++i) {
        const auto& rect = positions->at(i);
        auto& b = page.buttons[i];
        b.x = rect.x;
        b.y = rect.y;
        b.width = rect.width;
        b.height = rect.height;
    }
}

void validate(const Layout& pages) {
    std::vector<PkSetupControl> rows;
    for (size_t i = 0; i < pages.size(); ++i)
        collect(pages[i], static_cast<unsigned>(i), rows);
    if (auto index = puck::abi::Documents().checkLayout(rows))
        throw InvalidPage(pages.at(*index).live);
}

bool same(const Page& a, const Page& b) {
    for (size_t i = 0; i < a.count; ++i) {
        const auto& left = a.buttons[i];
        const auto& right = b.buttons[i];
        if (left.x != right.x || left.y != right.y || left.width != right.width ||
            left.height != right.height)
            return false;
    }
    return true;
}

void store(Json& wheel, const Layout& pages) {
    validate(pages);
    wheel.erase("setup");
    for (size_t i = 0; i < pages.size(); ++i)
        if (!same(pages[i], factory[i]))
            wheel["setup"][pages[i].name] = document(pages[i]);
}

void restore(const Json& wheel, Layout& pages) {
    pages = factory;
    if (!wheel.contains("setup"))
        return;
    const auto& saved = wheel.at("setup");
    size_t count = 0;
    for (auto& page : pages) {
        if (saved.contains(page.name)) {
            read(page, saved.at(page.name).dump());
            ++count;
        }
    }
    if (!saved.is_object() || count != saved.size())
        throw std::runtime_error("Unknown setup page");
    validate(pages);
}
} // namespace setup_layout
