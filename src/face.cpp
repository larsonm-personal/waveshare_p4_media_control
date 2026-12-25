#include "face.h"
#include "paint.h"
#include <algorithm>
#include <cmath>

namespace puck {
// Metadata arrives as UTF-8 from the JSON adapters. Preserve supported glyphs
// (including the LVGL icons), replacing each missing glyph once.
std::string fitLine(const std::string& text, int width, const lv_font_t& font, int spacing) {
    std::string line;
    for (size_t i = 0; i < text.size();) {
        const auto start = i;
        const unsigned char first = text[i++];
        if (first < 128) {
            line += first < 32 || first == 127 ? ' ' : static_cast<char>(first);
            continue;
        }
        uint32_t code = first & (first < 0xe0 ? 0x1f : first < 0xf0 ? 0x0f : 0x07);
        while (i < text.size() && (text[i] & 0xc0) == 0x80)
            code = (code << 6) | (text[i++] & 0x3f);
        lv_font_glyph_dsc_t glyph;
        if (lv_font_get_glyph_dsc(&font, &glyph, code, 0) && !glyph.is_placeholder)
            line.append(text, start, i - start);
        else
            line += '?';
    }
    auto fits = [&](const std::string& value) {
        lv_point_t size;
        lv_text_get_size(&size, value.c_str(), &font, spacing, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
        return size.x <= width;
    };
    if (fits(line)) return line;
    // Find the longest prefix that fits together with the dots.
    size_t low = 0, high = line.size();
    while (low < high) {
        const auto middle = (low + high + 1) / 2;
        size_t end = middle;
        while (end < line.size() && (line[end] & 0xc0) == 0x80) ++end;
        if (fits(line.substr(0, end) + "...")) low = end;
        else high = middle - 1;
    }
    if (!low && !fits("...")) return "";
    return line.substr(0, low) + "...";
}

namespace {
constexpr Ink disabled = 0x586b79;
void scenes(const Paint& p, const Face& f) {
    const bool on = f.canTurnOff;
    struct Tile {
        int x, y, angle;
        const char* symbol;
        Scene scene;
        Ink color;
    };
    const Tile tiles[] = {
        {-103,-103,180, LV_SYMBOL_VIDEO,     Scene::disc,   0x8fc9ff},
        { 103,-103,270, LV_SYMBOL_PLAY,      Scene::shield, mint},
        {-103, 103, 90, LV_SYMBOL_IMAGE,     Scene::roku,   0xd1b0ff},
        { 103, 103,  0, LV_SYMBOL_BLUETOOTH, Scene::phone,  0xffc886}
    };
    for (auto& t : tiles) {
        p.arc(0,0,227,147,t.angle+1,t.angle+89,0x16212b);
        p.arc(0,0,227,4,t.angle+1,t.angle+89,t.color);
        p.text(t.x,t.y-18,90,t.symbol,lv_font_montserrat_36,t.color);
        p.text(t.x,t.y+28,130,name(t.scene),lv_font_montserrat_22,white);
    }
    p.circle(0,0,menuHub,0x0b1117,0x293743);
    if (!on && !f.notice.empty()) {
        const Ink ink = f.warning ? coral : mint;
        p.text(0,-30,80,f.warning ? LV_SYMBOL_WARNING : LV_SYMBOL_REFRESH,lv_font_montserrat_22,ink);
        p.text(0,3,132,f.notice,lv_font_montserrat_18,white);
        p.text(0,29,118,f.detail,lv_font_montserrat_16,ink);
        return;
    }
    p.text(0,-17,80,on ? LV_SYMBOL_POWER : LV_SYMBOL_LIST,lv_font_montserrat_28,on ? coral : mint);
    p.text(0,21,120,on ? "All off" : "Scenes",lv_font_montserrat_18,white);
}

void controls(const Paint& p, const Face& f) {
    const Ink volume = f.controls.volume ? white : disabled;
    const Ink transport = f.controls.playback ? white : disabled;
    for (int a : {46,136,226,316}) {
        Ink bg = 0x18232d;
        if (a == 226 && f.muted) bg = 0x462624;
        if (a == 46 && (f.controls.playback || f.volumeOnly)) bg = 0x133332;
        p.arc(0,0,212,212-hub-3,a,(a+88)%360,bg);
    }
    p.text(0,-178,100,f.muted ? LV_SYMBOL_MUTE : LV_SYMBOL_VOLUME_MAX,
           lv_font_montserrat_32,f.muted ? coral : volume);
    if (f.volumeOnly) {
        p.text(-178,0,68,LV_SYMBOL_MINUS,lv_font_montserrat_28,volume);
        p.text(178,0,68,LV_SYMBOL_PLUS,lv_font_montserrat_28,volume);
        p.text(0,177,156,"DENON",lv_font_montserrat_16,mint,LV_TEXT_ALIGN_CENTER,2);
        return;
    }
    p.text(-178,0,68,LV_SYMBOL_PREV,lv_font_montserrat_28,transport);
    p.text( 178,0,68,LV_SYMBOL_NEXT,lv_font_montserrat_28,transport);
    p.text(0,177,96,f.playing ? LV_SYMBOL_PAUSE : LV_SYMBOL_PLAY,lv_font_montserrat_36,f.controls.playback ? mint : disabled);
}

void meter(const Paint& p, int level, bool muted) {
    const int ticks = std::clamp(level,0,100) * 60 / 100;
    for (int i = 0; i < 60; ++i) {
        int angle = (122 + 5*i) % 360;
        p.arc(0,0,227,(i % 5 == 0 ? 11 : 8),angle,(angle+3)%360,
              i < ticks ? (muted ? coral : mint) : 0x30414a);
    }
}

void center(const Paint& p, const Face& f) {
    p.text(0,-104,148,f.source,lv_font_montserrat_18,mint,LV_TEXT_ALIGN_CENTER,1);
    if (f.muted) {
        p.text(0,-56,230,"Muted",lv_font_montserrat_36,coral);
    } else {
        lv_point_t size;
        lv_text_get_size(&size,f.volume.c_str(),&lv_font_montserrat_48,0,0,LV_COORD_MAX,LV_TEXT_FLAG_NONE);
        p.text(f.units.empty() ? 0 : -16,-56,180,f.volume,lv_font_montserrat_48,white);
        p.text(size.x/2+10,-48,50,f.units,lv_font_montserrat_18,soft);
    }
    const bool compact = !f.notice.empty() && f.progress >= 0;
    p.text(0,compact ? -13 : -5,248,f.audio,lv_font_montserrat_20,white);
    p.text(0,compact ? 10 : 23,240,f.detail,lv_font_montserrat_16,soft);
    if (!f.notice.empty())
        p.text(0,compact ? 33 : 56,225,f.notice,lv_font_montserrat_16,f.warning ? coral : mint);
    if (f.progress >= 0) {
        p.box(-95,55,116,4,2,0x2b3b46);
        if (f.progress) p.box(-95,55,std::max(2,116*f.progress/100),4,2,mint);
        p.text(63,56,76,f.time,lv_font_montserrat_16,white);
    }
    p.box(-62,79,124,34,17,0x1b2a33);
    p.text(0,96,114,f.volumeOnly ? "Simulated" : f.readOnly() ? "Read only" : LV_SYMBOL_LIST "   Scenes",lv_font_montserrat_14,white);
}
} // namespace

void drawFace(lv_layer_t* layer, int x, int y, const Face& f) {
    const Paint p{layer,x+radius,y+radius};
    p.circle(0,0,radius,0x000000);
    if (f.screen != Screen::awake) return;
    if (f.menu) {
        scenes(p,f);
        return;
    }
    p.circle(0,0,hub,0x090f14,0x23333e);
    if (f.readOnly()) {
        p.arc(0,0,212,65,0,360,0x101a21);
        p.text(0,-179,208,f.observer,lv_font_montserrat_14,soft,LV_TEXT_ALIGN_CENTER,2);
        p.text(0,177,165,LV_SYMBOL_EYE_OPEN,lv_font_montserrat_24,mint);
    } else {
        controls(p,f);
    }
    meter(p,f.level,f.muted);
    center(p,f);
}
} // namespace puck
