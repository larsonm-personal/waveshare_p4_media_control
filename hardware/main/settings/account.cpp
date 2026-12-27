#include "account.h"
#include "updates/update_view.h"
#include <nlohmann/json.hpp>
#include <algorithm>

namespace maintenance::account {

bool apply(const std::string& proposal) {
    const bool saved = session.apply(proposal);
    session.discard();
    return saved;
}

void review(const std::string& proposal) {
    using namespace update_view;
    const auto doc = nlohmann::json::parse(proposal);
    line("Home Assistant", 88, &lv_font_montserrat_28);
    if (doc.is_null()) {
        line("Forget token and links?", 173);
        line("Revoke the token in HA too", 236, &lv_font_montserrat_16, style.dial.secondary);
    } else {
        auto scroll = [](const std::string& text, int y) {
            auto* obj = line(text.c_str(), y, &lv_font_montserrat_16);
            lv_obj_set_width(obj, 366);
            lv_obj_set_style_text_align(obj, LV_TEXT_ALIGN_CENTER, 0);
            lv_label_set_long_mode(obj, LV_LABEL_LONG_MODE_SCROLL_CIRCULAR);
        };
        scroll(doc.at("origin").get<std::string>(), 145);
        auto links = doc.at("switches");
        if (doc.contains("lighting_scenes"))
            links.update(doc.at("lighting_scenes"));
        line((std::to_string(links.size()) + " HA links").c_str(), 184, labelFont(), style.dial.accent);
        if (links.empty())
            scroll("No assignments", 234);
        // Keep common one- and two-outlet rooms readable without a moving line.
        std::string rows[3];
        size_t i = 0;
        for (const auto& [id, link] : links.items()) {
            auto& row = rows[std::min<size_t>(i++, 2)];
            if (!row.empty())
                row += "    /    ";
            row += id + " = " + link.at("entity_id").get<std::string>();
        }
        for (int row = 0; row < 3; ++row)
            if (!rows[row].empty())
                scroll(rows[row], 220 + row * 24);
#ifdef PUCK_OTA_DEMO
        line("Simulated server only", 301, &lv_font_montserrat_16, style.dial.secondary);
#endif
    }
    buttons(doc.is_null() ? layout::forget : layout::settings);
}

} // namespace maintenance::account
