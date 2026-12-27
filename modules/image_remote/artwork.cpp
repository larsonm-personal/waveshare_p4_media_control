#include "artwork.h"
#include "schema.h"
#include <tinyxml2.h>
#include <cctype>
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

void check(const XMLElement& node, int depth) {
    const string tag = node.Name();
    require(depth < 20 && oneOf(tag, {"svg", "title", "desc", "defs", "style", "g", "path", "polygon",
                                      "polyline", "rect", "circle", "ellipse", "line", "text", "tspan",
                                      "linearGradient", "radialGradient", "stop"}),
            "Unsupported SVG element");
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
        check(*child, depth + 1);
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

bool prepareArtwork(Json& document, string& svg, bool hideApps) {
    const auto& image = document.at("image");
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
    check(*root, 0);
    if (!hideApps)
        return false;
    auto& buttons = document.at("buttons");
    std::set<string> hidden;
    for (const auto& key : buttons) {
        const auto& id = key.at("id").get_ref<const string&>();
        if (oneOf(id, {"netflix", "prime", "disney", "lg_channels", "news", "youtube", "sling", "alexa"}))
            hidden.insert("key-" + id);
    }
    if (hidden.empty() || hidden.size() == buttons.size())
        return false;
    buttons.erase(
        std::remove_if(buttons.begin(), buttons.end(),
                       [&](const Json& key) { return hidden.count("key-" + key.at("id").get<string>()); }),
        buttons.end());
    removeKeys(*root, hidden);
    tinyxml2::XMLPrinter printer(nullptr, true);
    xml.Print(&printer);
    svg.assign(printer.CStr(), printer.CStrSize() - 1);
    return true;
}
} // namespace image_remote
