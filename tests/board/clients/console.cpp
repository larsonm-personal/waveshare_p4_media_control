#include "storage/layout.h"
#include "console.h"
#include "browser.h"
#include "usb/drive.h"
#include "peripherals/station.h"
#include "webmin/server.h"
#include "esp_idf/console.h"
#include <usb_upload.h>
#include <cstdio>
#include <cstring>

namespace ota_trial {
using namespace maintenance;
namespace {
dial_test::Console console;
bool selectHostFile(const char* line) {
    if (!std::strncmp(line, "file ", 5))
        pc.file = DriveFile::app;
    else if (image.source == Path::drive && !std::strncmp(line, "edit ", 5))
        pc.file = DriveFile::wifi;
    else if (image.source == Path::drive && !std::strncmp(line, "docs ", 5))
        pc.file = DriveFile::settings;
    else
        return false;
    return true;
}

Screen sendFile() {
    if (!pc.size || pc.size > puck::flash::slot) {
        job.fail("Invalid size");
        return Screen::failed;
    }
    if (!openHost(pc)) {
        job.fail(pc.problem);
        return Screen::failed;
    }
    Screen next = Screen::failed;
    switch (image.source) {
    case Path::lan:
        lan::upload(pc);
        next = webmin::finishUpload();
        break;
    case Path::usb: {
        firmware::usb::Upload receiver(image);
        if (uploadUsb(pc, receiver) && receiver.pending())
            next = Screen::review;
        break;
    }
    case Path::drive:
        if (copyDrive(pc))
            next = Screen::copied;
        break;
    }
    closeHost();
    if (next == Screen::failed && pc.problem)
        job.fail(pc.problem);
    return next;
}

Screen eject() {
    const auto next = drive::eject();
    if (next == Screen::review && pc.fault == Fault::changedFile && !changeSector()) {
        job.fail("Fault injection failed");
        return Screen::failed;
    }
    return next;
}

void unplug(Screen shown) {
    if (image.source == Path::lan && (shown == Screen::login || shown == Screen::armed))
        start(Screen::closing, [] { return Screen::menu; });
    else if (shown == Screen::wheelReview || shown == Screen::wifiReview ||
             (image.source == Path::drive && shown == Screen::reading) ||
             (image.source != Path::usb && shown == Screen::review))
        std::printf("OTA data link closed, review stays local\n");
    else if (shown != Screen::failed)
        stop("Disconnected");
}
} // namespace

const char* readLine() {
    return console.poll();
}

void poll(sim::DemoDial& room, Screen shown, puck::Millis now) {
    const auto path = image.source;
    if (shown == Screen::live) {
        if (const char* line = console.poll()) {
            // The keyboard is still a local peripheral while the web client mirrors the panel.
            if (!std::strncmp(line, "kbd ", 4))
                keyboardInput(line + 4, now);
            else if (!std::strncmp(line, "input ", 6))
                lan::sendGesture(line + 6);
            else if (!std::strcmp(line, "unplug"))
                job.cancel = true;
            else if (!std::strcmp(line, "lastseconds"))
                webmin::portal.lastSeconds();
            else
                station::interrupt(room, line, now);
        }
        return;
    }
    if (shown == Screen::loadingSettings) {
        if (const auto* line = console.poll()) {
            if (station::interrupt(room, line, now) || !std::strcmp(line, "unplug"))
                stop("Disconnected");
        }
        return;
    }
    if (shown != Screen::login && shown != Screen::armed && shown != Screen::copied &&
        shown != Screen::review && shown != Screen::receiving && shown != Screen::reading &&
        shown != Screen::wheelReview && shown != Screen::wifiReview)
        return;
    if (pc.cable && shown == Screen::receiving)
        return;
    const bool online = path == Path::lan && (shown == Screen::login || shown == Screen::armed);
    if (online && !webmin::refresh(shown))
        return;
    const auto* line = console.poll();
    if (!line || (online && (station::interrupt(room, line, now) || browserCommand(shown, line))))
        return;
    if (shown == Screen::armed && path == Path::drive && !std::strcmp(line, "handsets")) {
        start(Screen::reading, inspectHandsets);
        return;
    }
    if (shown == Screen::armed && path == Path::drive && !std::strcmp(line, "edit-handsets")) {
        start(Screen::reading, editHandsets);
        return;
    }
    if (shown == Screen::armed && path == Path::drive && !std::strcmp(line, "layouts")) {
        checkLayouts(room.defaults.pages);
        return;
    }
    if (shown == Screen::armed && path == Path::usb && !std::strcmp(line, "cable")) {
        pc.cable = true;
        start(Screen::receiving, [] { return uploadCable() ? Screen::review : Screen::failed; });
    } else if (shown == Screen::armed && selectHostFile(line)) {
        pc.selectFile(line + 5);
        start(Screen::receiving, sendFile);
    } else if (path == Path::drive && !std::strcmp(line, "eject")) {
        if (shown == Screen::copied)
            start(Screen::reading, eject);
        else if (shown == Screen::armed)
            stop();
    } else if (!std::strcmp(line, "unplug"))
        unplug(shown);
    else
        std::printf("OTA busy\n");
}
} // namespace ota_trial
