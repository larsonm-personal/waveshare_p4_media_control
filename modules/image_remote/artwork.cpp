#include "artwork.h"
#include "schema.h"
#include <tinyxml2.h>
#include <cctype>
#include <map>
#include <numeric>
#include <set>
#include <utility>

namespace image_remote {
namespace {
using namespace schema;
using tinyxml2::XMLElement;

void lowercase(string& value) {
    std::transform(value.begin(), value.end(), value.begin(),
                   [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
}

void paint(string value) {
    // The only resource references in handset artwork are local gradients.
    for (size_t at = 0; (at = value.find("url(#", at)) != string::npos;) {
        const auto end = value.find_first_not_of(
            "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-", at + 5);
        require(end != string::npos && end > at + 5 && value[end] == ')', "Bad gradient reference");
        value.erase(at, end - at + 1);
    }
    lowercase(value);
    require(value.find("url(") == string::npos && value.find("data:") == string::npos &&
                value.find_first_of("@\\") == string::npos,
            "Expected local paint");
}

void check(const XMLElement& node, int depth, std::set<string>& keys, bool insideKey = false) {
    const string tag = node.Name();
    require(depth < 20 && oneOf(tag, {"svg", "title", "desc", "defs", "style", "g", "path", "polygon",
                                      "polyline", "rect", "circle", "ellipse", "line", "text", "tspan",
                                      "linearGradient", "radialGradient", "stop"}),
            "Unsupported SVG element");
    if (const char* id = node.Attribute("id"); id && std::string_view(id).starts_with("key-")) {
        require(!insideKey && keys.insert(id).second, "Duplicate or nested SVG key");
        insideKey = true;
    }
    for (auto* a = node.FirstAttribute(); a; a = a->Next()) {
        string key = a->Name();
        lowercase(key);
        require(!key.starts_with("on") && !key.ends_with("href") && key.find(':') == key.npos &&
                    (!depth || key != "xmlns"),
                "Unexpected SVG attribute");
        paint(a->Value());
    }
    if (tag == "style") {
        // A comment or CDATA boundary can split one stylesheet into several text nodes.
        string css;
        for (auto* child = node.FirstChild(); child; child = child->NextSibling()) {
            require(!child->ToElement(), "Expected CSS text");
            if (child->ToText())
                css += child->Value();
        }
        paint(std::move(css));
    }
    for (auto* child = node.FirstChildElement(); child; child = child->NextSiblingElement())
        check(*child, depth + 1, keys, insideKey);
}

// Merge vertical projections before filtering. Even a narrow surviving key
// keeps the entire row, including a rocker spanning several shorter keys.
struct Row {
    int top, bottom;
    bool visible;
};

struct Collapse {
    // Original bottom edge and length of each removed band.
    std::vector<std::pair<int, int>> bands;
    int removed = 0;

    int offset(int y) const {
        int delta = 0;
        for (const auto& [bottom, size] : bands)
            if (bottom <= y)
                delta += size;
        return delta;
    }
};

Collapse gaps(const Json& buttons, const std::set<string>& hidden) {
    std::vector<Row> spans;
    for (const auto& key : buttons) {
        Row span{8192, 0, !hidden.count("key-" + key.at("id").get<string>())};
        for (const auto& point : key.at("polygon")) {
            const auto y = point.at(1).get<int>();
            span.top = std::min(span.top, y);
            span.bottom = std::max(span.bottom, y);
        }
        spans.push_back(span);
    }
    std::sort(spans.begin(), spans.end(), [](const Row& a, const Row& b) { return a.top < b.top; });
    std::vector<Row> rows;
    for (auto row : spans) {
        if (rows.empty() || row.top >= rows.back().bottom) {
            rows.push_back(row);
        } else {
            auto& last = rows.back();
            last.bottom = std::max(last.bottom, row.bottom);
            last.visible = last.visible || row.visible;
        }
    }
    Collapse result;
    for (size_t i = 0; i < rows.size();) {
        if (rows[i].visible) {
            ++i;
            continue;
        }
        const auto first = i;
        while (i < rows.size() && !rows[i].visible)
            ++i;
        // Preserve the larger adjacent gutter between surviving rows, and
        // the original end margins when the first or last rows disappear.
        const int top = rows[first].top, bottom = rows[i - 1].bottom;
        const int above = first ? top - rows[first - 1].bottom : 0;
        const int below = i < rows.size() ? rows[i].top - bottom : 0;
        const int trim = !first ? below : i == rows.size() ? above : std::min(above, below);
        result.bands.emplace_back(bottom, bottom - top + trim);
        result.removed += bottom - top + trim;
    }
    return result;
}

// Only reflow plain lines below the keys. A custom logo, transformed text
// or a shared baseline keeps the author's layout. Fit before row removal
// so previews and packs start from the same baselines.
int fitFooter(XMLElement& root, const Json& image, const Json& buttons) {
    const int height = image.at("height").get<int>();
    XMLElement* footer = nullptr;
    bool hasCase = false;
    for (auto* group = root.FirstChildElement("g"); group; group = group->NextSiblingElement("g")) {
        if (group->Attribute("id", "case"))
            hasCase = true;
        if (group->Attribute("id", "footer"))
            footer = group;
    }
    if (!hasCase || !footer || !footer->FirstChildElement() || footer->Attribute("transform"))
        return height;

    int bottom = 0;
    for (const auto& key : buttons) {
        const auto& polygon = key.at("polygon");
        bottom = std::accumulate(polygon.begin(), polygon.end(), bottom, [](int y, const Json& point) {
            return std::max(y, point.at(1).get<int>());
        });
    }
    const int gap = std::max(1, image.at("width").get<int>() / 40);
    int cursor = bottom + 3 * gap, previous = bottom;
    std::vector<std::pair<XMLElement*, int>> lines;
    for (auto* line = footer->FirstChildElement(); line; line = line->NextSiblingElement()) {
        if (std::string_view(line->Name()) != "text" || line->FirstChildElement() ||
            line->Attribute("transform") || line->Attribute("dy") || line->Attribute("rotate"))
            return height;
        const auto units = [line](const char* name) {
            const char* value = line->Attribute(name);
            const std::string_view digits = value ? value : "";
            return !digits.empty() && digits.size() <= 4 &&
                           digits.find_first_not_of("0123456789") == digits.npos
                       ? line->IntAttribute(name)
                       : 0;
        };
        const int y = units("y"), size = units("font-size");
        // Reserve a full em above the baseline and a fifth below.
        const int baseline = cursor + size;
        if (!size || y <= previous || baseline > y)
            return height;
        lines.emplace_back(line, baseline);
        cursor = baseline + (size + 4) / 5 + gap;
        previous = y;
    }
    const int fitted = cursor + 3 * gap; // Includes one gap after the final line.
    if (fitted >= height)
        return height;
    for (const auto& [line, y] : lines)
        line->SetAttribute("y", y);
    return fitted;
}

void transform(XMLElement& node, string prefix) {
    if (const auto* existing = node.Attribute("transform"))
        prefix += string(" ") + existing;
    node.SetAttribute("transform", prefix.c_str());
}

// Translate shapes as units. The board draws text with its own fonts from
// absolute y coordinates, so keep label baselines explicit in the SVG.
void reposition(XMLElement& parent, const std::map<string, int>& offsets, int removed, double scale,
                int shift = 0) {
    for (auto* node = parent.FirstChildElement(); node; node = node->NextSiblingElement()) {
        const std::string_view tag = node->Name();
        if (tag == "defs" || tag == "style" || tag == "title" || tag == "desc")
            continue;
        if (const auto* id = node->Attribute("id")) {
            if (std::string_view(id) == "case") {
                transform(*node, "scale(1 " + std::to_string(scale) + ")");
                continue;
            }
            if (std::string_view(id) == "footer")
                shift = removed;
            else if (const auto found = offsets.find(id); found != offsets.end())
                shift = found->second;
        }
        if (tag == "g") {
            reposition(*node, offsets, removed, scale, shift);
        } else if (shift) {
            if (tag == "text" && node->Attribute("y"))
                node->SetAttribute("y", node->DoubleAttribute("y") - shift);
            else
                transform(*node, "translate(0 -" + std::to_string(shift) + ")");
        }
    }
}

void compact(Json& image, Json& buttons, XMLElement& root, const Collapse& cut, int height) {
    std::map<string, int> offsets;
    for (auto& key : buttons) {
        auto& points = key.at("polygon");
        const int shift = cut.offset(points.front().at(1).get<int>());
        offsets.emplace("key-" + key.at("id").get<string>(), shift);
        for (auto& point : points)
            point[1] = point.at(1).get<int>() - shift;
    }
    reposition(root, offsets, cut.removed, double(height) / image.at("height").get<int>());
    image["height"] = height;
    root.SetAttribute("height", height);
    root.SetAttribute("viewBox",
                      ("0 0 " + image.at("width").dump() + " " + image.at("height").dump()).c_str());
}

void removeKeys(XMLElement& parent, const std::set<string>& hidden) {
    for (auto* key = parent.FirstChildElement(); key;) {
        auto* next = key->NextSiblingElement();
        const auto* id = key->Attribute("id");
        if (id && hidden.count(id)) {
            // Stock and traced layouts put the caption after its polygon.
            if (std::string_view(key->Name()) == "polygon" && next &&
                std::string_view(next->Name()) == "text") {
                auto* caption = next;
                next = next->NextSiblingElement();
                parent.DeleteChild(caption);
            }
            parent.DeleteChild(key);
        } else
            removeKeys(*key, hidden);
        key = next;
    }
}
} // namespace

bool prepareArtwork(Json& document, string& svg, const Json& hideTags) {
    std::vector<bool> hidden;
    for (const auto& key : document.at("buttons")) {
        bool hide = false;
        if (key.contains("tags")) {
            const auto& tags = key.at("tags");
            hide = std::any_of(tags.begin(), tags.end(), [&](const Json& tag) {
                return std::find(hideTags.begin(), hideTags.end(), tag) != hideTags.end();
            });
        }
        hidden.push_back(hide);
    }
    return prepareSelected(document, svg, hidden);
}

bool prepareSelected(Json& document, string& svg, const std::vector<bool>& selections) {
    auto& image = document.at("image");
    const string width = std::to_string(image.at("width").get<int>());
    const string height = std::to_string(image.at("height").get<int>());
    tinyxml2::XMLDocument xml;
    require(svg.find('\0') == string::npos && svg.find("<!DOCTYPE") == string::npos &&
                svg.find("<?xml-stylesheet") == string::npos &&
                xml.Parse(svg.data(), svg.size()) == tinyxml2::XML_SUCCESS,
            "Invalid SVG");
    auto* root = xml.RootElement();
    require(root && !root->NextSiblingElement() && std::string_view(root->Name()) == "svg" &&
                root->Attribute("xmlns", "http://www.w3.org/2000/svg") &&
                root->Attribute("width", width.c_str()) && root->Attribute("height", height.c_str()) &&
                root->Attribute("viewBox", ("0 0 " + width + " " + height).c_str()),
            "SVG dimensions do not match");
    std::set<string> keys;
    check(*root, 0, keys);
    auto& buttons = document.at("buttons");
    std::set<string> hidden;
    require(selections.size() == buttons.size(), "Mismatched drawing selection");
    for (size_t i = 0; i < buttons.size(); ++i) {
        const auto& key = buttons.at(i);
        if (!key.contains("tags") || key.at("tags").empty()) {
            require(!selections[i], "An untagged key cannot be hidden");
            continue;
        }
        const auto id = "key-" + key.at("id").get<string>();
        require(keys.count(id), "Missing SVG artwork for " + id);
        if (selections[i])
            hidden.insert(id);
    }
    require(hidden.size() < buttons.size(), "Keep at least one button visible");
    const int fitted = fitFooter(*root, image, buttons);
    const bool resized = fitted != image.at("height").get<int>();
    if (hidden.empty() && !resized)
        return false;
    Collapse cut;
    if (!hidden.empty()) {
        cut = gaps(buttons, hidden);
        buttons.erase(std::remove_if(
                          buttons.begin(), buttons.end(),
                          [&](const Json& key) { return hidden.count("key-" + key.at("id").get<string>()); }),
                      buttons.end());
        removeKeys(*root, hidden);
    }
    if (resized || cut.removed)
        compact(image, buttons, *root, cut, fitted - cut.removed);
    tinyxml2::XMLPrinter printer(nullptr, true);
    xml.Print(&printer);
    svg.assign(printer.CStr(), printer.CStrSize() - 1);
    return true;
}
} // namespace image_remote
