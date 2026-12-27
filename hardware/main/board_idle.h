#pragma once
#include "storage/wheel_store.h"
#include "updates/signed_app.h"
#include <dial_defaults.h>
#include <keyboard/shortcut_menu.h>
#include <install.h>
#include <esp_system.h>

// Factory board before equipment is linked. Only local settings can change.
class IdleDial {
    trial::WheelStore storage;
    bool loaded;
    sim::ShortcutMenu keyboard;

public:
    puck::Face face;
    puck::Power power;
    trial::WheelStore& wheel() { return storage; }
    bool settingsOk() const { return loaded; }

    explicit IdleDial(puck::Millis now) {
        const auto defaults = storage.boot();
        const auto id = firmware::running();
        face.settings = defaults.settings;
        face.pages = defaults.pages;
        face.observer = "MEDIA PUCK";
        face.observerSettings = true;
        face.source = "Offline";
        face.audio = std::string("v") + id.version;
        face.detail = std::string("Build ") + id.build;
        face.notice = "No equipment linked";
        face.displaySave = puck::DisplaySave::ready;
        face.restore = puck::Restore::ready;
        face.syncSettings();
        keyboard.configure(
            face, defaults, defaults.shortcuts,
            [this](const auto& shortcuts) { return storage.saveShortcuts(shortcuts); }, false);
        loaded = storage.load(face.settings);
        if (!loaded) {
            face.notice = "Settings unavailable";
            face.warning = true;
        }
        power.accept(now, puck::Key::wake);
    }

    void press(puck::Key key, puck::Millis now) {
        using namespace puck;
        if (signed_app::checking())
            return;
        if (power.accept(now, key)) {
            if (keyboard.press(face, key, now))
                return;
            if (key == Key::saveDisplay) {
                face.displaySave = storage.save(face.settings) ? DisplaySave::saved : DisplaySave::failed;
            } else if (key == Key::restoreDefaults)
                face.restore = Restore::confirm;
            else if (key == Key::cancelDefaults)
                face.restore = Restore::ready;
            else if (key == Key::confirmDefaults && face.restore == Restore::confirm) {
                // Rebuild the dial on the startup task, outside the LVGL callback.
                if (storage.clear())
                    esp_restart();
                face.restore = Restore::failed;
            } else
                face.displayKey(key);
        }
        face.screen = power.screen;
    }

    bool turn(int steps, puck::Millis now) {
        if (signed_app::checking() || !power.accept(now, puck::Key::none, true))
            return false;
        face.screen = power.screen;
        if (face.scrolling() && face.restore != puck::Restore::confirm)
            face.list.turnSettings(steps);
        return true;
    }

    bool tick(puck::Millis now) {
        power.update(now, false, face.settings);
        if (face.screen == power.screen)
            return false;
        face.screen = power.screen;
        return true;
    }
};
