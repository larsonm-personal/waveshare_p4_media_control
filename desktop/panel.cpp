#include "panel.h"
#include "face.h"
#include "paint.h"
#include <cmath>

namespace sim {
using namespace puck;
namespace {
struct Button { Tool tool; const char* label; };
using Buttons = std::array<Button,8>;
constexpr Buttons buttons{{
    {Tool::quieter,LV_SYMBOL_MINUS "   0.5 dB"}, {Tool::louder,LV_SYMBOL_PLUS "   0.5 dB"},
    {Tool::motion,"Shake"}, {Tool::power,LV_SYMBOL_POWER "   Wake"},
    {Tool::dark,"Screen off"}, {Tool::advance,"+4 hours"},
    {Tool::plugTest,"Plug B normal"}, {Tool::retry,"Retry scene"}
}};
constexpr Buttons dialButtons{{
    {Tool::input,"Input"}, {Tool::sound,"Sound mode"},
    {Tool::compression,"Compression"}, {Tool::dynamicVolume,"Dynamic Vol"},
    {Tool::remote,"Remote -2 dB"}, {Tool::loss,"Drop reply"},
    {Tool::link,"Go offline"}, {Tool::standby,"Standby"}
}};
constexpr int buttonX(int i) { return 634 + 156*(i%2); }
constexpr int buttonY(int i) { return 404 + 54*(i/2); }
constexpr int bw = 144, bh = 42;

void bezel(const Paint& p, int rotation) {
    p.circle(cx,cy+8,rim+3,0x070a0e);
    p.circle(cx,cy,rim,0x343c45,0x7b848e);
    p.circle(cx,cy,rim-3,0x171c23,0x0d1218);
    for (int i = 0; i < 120; ++i) {
        const int angle = (i*3 + 270 + rotation) % 360;
        p.arc(cx,cy,261,i%5 == 0 ? 17 : 10,angle,(angle+1)%360,
              i == 0 ? mint : (i%5 == 0 ? 0x7d8891 : 0x394450));
    }
    p.circle(cx,cy,241,0x040608,0x59636e);
    p.circle(cx,cy,235,0x000000,0x1b262e);
}

void label(const Paint& p, int y, const std::string& text, const lv_font_t& font, Ink ink) {
    p.text(784,y,300,text,font,ink,LV_TEXT_ALIGN_LEFT);
}

void row(const Paint& p, int y, const char* title, const std::string& value) {
    p.text(696,y,124,title,lv_font_montserrat_14,soft,LV_TEXT_ALIGN_LEFT);
    p.text(846,y,176,value,lv_font_montserrat_16,white,LV_TEXT_ALIGN_RIGHT);
    p.box(634,y+21,300,1,0,0x2a333d);
}
} // namespace

Tool toolAt(int x, int y, bool dialDemo) {
    const auto& tools = dialDemo ? dialButtons : buttons;
    for (int i = 0; i < static_cast<int>(tools.size()); ++i) {
        if (tools[i].tool == Tool::none) continue;
        const int left = buttonX(i), top = buttonY(i);
        if (x >= left && x < left+bw && y >= top && y < top+bh) return tools[i].tool;
    }
    return Tool::none;
}

bool onRim(int x, int y) {
    const int dx = x-cx, dy = y-cy;
    const int r2 = dx*dx + dy*dy;
    return r2 >= radius*radius && r2 <= rim*rim;
}

void Drag::begin(int x, int y) {
    last = std::atan2(y-cy,x-cx);
    remainder = 0;
}

int Drag::move(int x, int y) {
    constexpr double turn = 6.283185307179586;
    const double current = std::atan2(y-cy,x-cx);
    remainder += std::remainder(current-last, turn);
    last = current;
    const int steps = static_cast<int>(remainder / (turn/60));
    remainder -= steps * (turn/60);
    return steps;
}

void drawPanel(lv_layer_t* layer, const Dashboard& d, int rotation, Tool hover) {
    const Paint p{layer};
    p.box(0,0,width,height,0,0x10151b);
    p.box(604,0,360,height,0,0x171f28);
    p.box(604,0,1,height,0,0x28303b);
    bezel(p, rotation);
    drawFace(layer,cx-radius,cy-radius,d.face);
    const bool live = d.face.readOnly();
    const char* hint = "Drag the rim or scroll for volume. Click the center for scenes.";
    if (!d.face.controls.volume) hint = "Click the center for scenes.";
    if (!d.audioSummary.empty()) hint = d.audioSummary.c_str();
    if (d.face.menu) hint = "Choose a scene. Select the center to turn everything off.";
    if (d.face.menu && !d.face.canTurnOff) hint = "Choose a scene to start.";
    if (d.retry) hint = d.fault ? "Click Plug B until it reads normal, then click Retry scene." :
                                  "Click Retry scene to check the room again.";
    if (d.face.screen == Screen::dark) hint = "Shake, click the screen or turn the dial to wake.";
    if (d.face.screen == Screen::asleep) hint = "Deep sleep. Press Wake to resume.";
    if (d.dialDemo) hint = d.face.controls.volume ?
        "Turn the rim, tap +/- or press M to mute. All changes are simulated." :
        "Volume controls need a receiver reading.";
    if (live) hint = "Read-only session. Device controls are disabled.";
    p.text(cx,598,570,hint,lv_font_montserrat_14,soft);

    p.circle(639,41,4,(live || d.dialDemo) && !d.connected ? coral : mint);
    const char* mode = d.face.screen == Screen::awake ? "SIMULATOR" :
                       d.face.screen == Screen::dark ? "SIMULATOR   /   DARK" : "SIMULATOR   /   ASLEEP";
    const std::string title = d.dialDemo ? "DENON SIM   /   " + std::to_string(d.dialDemo->requests) + " SENT" :
                              live ? d.face.observer : mode;
    p.text(791,41,280,title,
           lv_font_montserrat_12,mint,LV_TEXT_ALIGN_LEFT,2);
    label(p,85,d.dialDemo ? "Main zone" : "Media puck",lv_font_montserrat_32,white);
    int y = 147;
    for (const auto& item : d.rows) {
        row(p,y,item.label.c_str(),item.value);
        y += 43;
    }
    const bool warnNote = d.face.warning && d.face.notice == d.note;
    label(p,337,d.status,lv_font_montserrat_22,d.face.warning && !warnNote ? coral : mint);
    label(p,368,d.note,lv_font_montserrat_14,warnNote ? coral : soft);
    if (live) {
        if (!d.audioRows[0].label.empty()) {
            int top = 427;
            for (const auto& control : d.audioRows) {
                row(p,top,control.label.c_str(),control.value);
                top += 43;
            }
            return;
        }
        label(p,451,"Read-only session",lv_font_montserrat_18,white);
        label(p,486,"The dial shows reported values.",lv_font_montserrat_14,soft);
        label(p,510,"Missing fields stay blank.",lv_font_montserrat_14,soft);
        if (!d.retry) {
            label(p,598,"Run without flags to simulate.",lv_font_montserrat_14,soft);
            return;
        }
        p.text(706,587,144,"Press R or click",lv_font_montserrat_14,soft);
    }
    const auto& tools = d.dialDemo ? dialButtons : buttons;
    for (int i = 0; i < static_cast<int>(tools.size()); ++i) {
        const auto& b = tools[i];
        if (b.tool == Tool::none || (live && b.tool != Tool::retry)) continue;
        const int x = buttonX(i), top = buttonY(i);
        const char* text = live ? "Retry reads" : b.label;
        bool armed = false;
        const bool level = b.tool == Tool::quieter || b.tool == Tool::louder;
        const bool disabled = (b.tool == Tool::retry && !d.retry) || (level && !d.face.controls.volume);
        if (b.tool == Tool::plugTest) {
            text = d.plugTest.c_str();
            armed = d.fault;
        }
        if (d.dialDemo) {
            if (b.tool == Tool::standby && !d.dialDemo->powered) text = "Power on";
            if (b.tool == Tool::link && !d.connected) text = "Reconnect";
            if (b.tool == Tool::loss && d.dialDemo->dropNext) {
                text = "Cancel drop";
                armed = true;
            }
        }
        const bool over = hover == b.tool && !disabled;
        p.box(x,top,bw,bh,9,over ? 0x364659 : 0x222e3a,
              armed ? coral : over || (b.tool == Tool::retry && d.retry) ? mint : 0x344452);
        p.text(x+bw/2,top+bh/2,132,text,lv_font_montserrat_16,disabled ? soft : armed ? coral : white);
    }
}
} // namespace sim
