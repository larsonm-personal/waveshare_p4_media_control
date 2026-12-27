#pragma once
#include "sample.h"
#include <string>
#include <string_view>

namespace trial {
// Synthetic load for both parsers. Put extra elements ahead of the fields
// we need, so the reader has to parse and search a larger list.
inline std::string largeReply() {
    constexpr std::string_view base = sample::info;
    constexpr auto start = base.find("<param");
    constexpr size_t bytes = 32 * 1024;
    std::string xml;
    xml.reserve(bytes);
    xml.append(base.substr(0, start));
    for (int i = 0; i < 240; ++i) {
        xml += "<param name=\"extra" + std::to_string(i) + "\">";
        xml.append(96, 'x');
        xml += "</param>";
    }
    const auto tail = base.substr(start);
    if (xml.size() + tail.size() < bytes)
        xml.resize(bytes - tail.size(), ' ');
    xml.append(tail);
    return xml;
}
} // namespace trial
