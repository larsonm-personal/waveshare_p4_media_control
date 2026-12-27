#include "face.h"
#include "ui/navigation.h"
#include <initializer_list>
#include <iostream>
#include <utility>
#include <vector>

// A complete off-screen host. The board supplies its own display and touch driver.
int main() {
    using namespace puck;
    lv_init();
    constexpr int side = ui::diameter;
    std::vector<uint32_t> pixels(side * side);
    auto* display = lv_display_create(side, side);
    lv_display_set_color_format(display, LV_COLOR_FORMAT_XRGB8888);
    lv_display_set_buffers(display, pixels.data(), nullptr, side * side * 4, LV_DISPLAY_RENDER_MODE_FULL);
    lv_display_set_flush_cb(display,
                            [](lv_display_t* d, const lv_area_t*, uint8_t*) { lv_display_flush_ready(d); });

    auto* touch = lv_indev_create();
    lv_indev_set_type(touch, LV_INDEV_TYPE_POINTER);
    lv_indev_set_mode(touch, LV_INDEV_MODE_EVENT);
    lv_indev_state_t state = LV_INDEV_STATE_RELEASED;
    lv_indev_set_user_data(touch, &state);
    lv_indev_set_read_cb(touch, [](lv_indev_t* input, lv_indev_data_t* data) {
        data->state = *static_cast<lv_indev_state_t*>(lv_indev_get_user_data(input));
        data->point = {ui::radius, ui::radius};
    });

    std::vector<Key> keys;
    const auto received = [&](std::initializer_list<Key> expected) {
        return std::exchange(keys, {}) == std::vector<Key>(expected);
    };
    FaceView dial(lv_screen_active(), 0, 0, [&](Key key) { keys.push_back(key); });
    Face model;
    model.controls = {true, true};
    model.source = "Example";
    model.showDb(-40.0);
    dial.show(model);
    lv_refr_now(display);
    state = LV_INDEV_STATE_PRESSED;
    lv_indev_read(touch);

    // The center now says All off. The same finger must not activate it.
    model.view = View::scenes;
    model.canTurnOff = true;
    dial.show(model);
    lv_refr_now(display);
    lv_indev_read(touch);
    state = LV_INDEV_STATE_RELEASED;
    lv_indev_read(touch);
    const bool heldOnce = received({Key::play});

    state = LV_INDEV_STATE_PRESSED;
    lv_indev_read(touch);
    state = LV_INDEV_STATE_RELEASED;
    lv_indev_read(touch);
    if (!heldOnce || !received({Key::off})) {
        std::cerr << "Expected Play on the first press and All off on the second.\n";
        return 1;
    }

    model.view = View::pairing;
    model.list = {0, 5};
    for (const char* id : {"a", "b", "c", "d", "e"})
        model.choices.rows.push_back({"Same model", "", true, false, id});
    dial.show(model);
    const auto press = [&] {
        state = LV_INDEV_STATE_PRESSED;
        lv_indev_read(touch);
    };
    const auto release = [&] {
        dial.show(model);
        state = LV_INDEV_STATE_RELEASED;
        lv_indev_read(touch);
    };
    press();
    dial.cancelTouch();
    release();
    if (!received({})) {
        std::cerr << "A cancelled press activated a row.\n";
        return 1;
    }
    press();
    std::swap(model.choices.rows[0], model.choices.rows[2]);
    release();
    press();
    ++model.listRevision;
    release();
    if (!received({})) {
        std::cerr << "A replacement result accepted a held tap.\n";
        return 1;
    }
    press();
    release();
    model.list.scrollPixels(30);
    dial.show(model);
    if (!received({Key::row3}) || !dial.gesture(233, 340, 233, 340) || !received({Key::row5}) ||
        model.selectedRow(Key::row5) != 4) {
        std::cerr << "Expected a stable tap and a partly visible fifth result.\n";
        return 1;
    }

    model.pages.menus[static_cast<std::size_t>(MenuSource::pairing)] = {false, Key::closeMenu};
    model.choices.cursor = 4;
    dial.show(model);
    if (dial.gesture(233, 340, 233, 340) || keyboardNavigation(model, 0x28) != Key::none) {
        std::cerr << "View-only results accepted a tap or Enter.\n";
        return 1;
    }
    model.choices.rows.clear();
    model.list = {};
    dial.show(model);
    if (!dial.gesture(233, 411, 233, 411) || !received({Key::closeMenu}) ||
        keyboardNavigation(model, 0x29) != Key::closeMenu) {
        std::cerr << "The empty menu lost its exit.\n";
        return 1;
    }

    // Even an identical tap key can point to a different device in a new scene.
    model.view = View::home;
    model.homeScene = "shield";
    dial.show(model);
    press();
    model.homeScene = "roku";
    release();
    press();
    model.homeScene = "";
    dial.show(model);
    model.homeScene = "roku";
    release();
    if (!received({})) {
        std::cerr << "A tap crossed a change of Home layout.\n";
        return 1;
    }
    press();
    dial.show(model);
    release();
    if (!received({Key::play})) {
        std::cerr << "Refreshing the same layout lost a tap.\n";
        return 1;
    }
    model.homeScene.reset();

    // With fractional scrolling, the Restore row can overlap both lower slots.
    model.view = View::settings;
    model.restore = Restore::ready;
    model.displaySave = DisplaySave::ready;
    model.hasPairing = model.hasShortcuts = true;
    model.pages.settings.sections = {Key::saveDisplay, Key::pairEquipment, Key::shortcuts,
                                     Key::restoreDefaults, Key::displayRows};
    model.syncSettings();
    model.list.scrollPixels(20);
    dial.show(model);
    if (dial.gesture(233, 123, 233, 123) || !dial.gesture(233, 303, 233, 303) ||
        !received({Key::restoreDefaults})) {
        std::cerr << "Save must stay local. Restore must open review.\n";
        return 1;
    }
    model.restore = Restore::confirm;
    dial.show(model);
    const auto confirm = ui::pageFor(model).taps;
    if (confirm.at(233, 303) != Key::none || confirm.at(233, 143) != Key::confirmDefaults ||
        dial.gesture(233, 143, 233, 143)) {
        std::cerr << "Restore needs a separate local confirmation.\n";
        return 1;
    }
    lv_indev_delete(touch);
    lv_display_delete(display);
}
