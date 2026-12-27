#include "clients/host.h"
#include "usb/link.h"
#include "usb/drive.h"
#include <usb_upload.h>

namespace maintenance::link {
bool enabled(Path path) {
    return path != Path::lan;
}
bool connected() {
    return true;
}
void close() {}

void open(Path path) {
    if (!enter(path, close))
        return;
    ota_trial::pc = {};
    if (path == Path::drive)
        start(Screen::mounting, [] { return drive::prepare() ? Screen::armed : Screen::failed; });
}

void reply(bool installed) {
    const auto bytes = firmware::usb::finishReply(installed);
    if (ota_trial::pc.cable)
        ota_trial::cableReply(bytes);
    else
        ota_trial::usbResult(ota_trial::pc, bytes, installed);
}
} // namespace maintenance::link
