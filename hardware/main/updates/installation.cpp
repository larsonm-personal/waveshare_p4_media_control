#include "session.h"
#include "usb/drive.h"
#include "usb/link.h"

namespace maintenance {
namespace {
Screen installImage() {
    if (image.source == Path::usb && !link::connected()) {
        job.fail("Disconnected");
        return Screen::failed;
    }
    const bool staged = image.source != Path::drive || drive::stage(image, job);
    const bool installed = staged && firmware::install(image.file);
    if (image.source == Path::usb)
        link::reply(installed);
    return installed ? Screen::reboot : Screen::failed;
}
} // namespace

// Only the local review button requests installation. The transport can
// finish staging bytes, but cannot advance from review on its own.
void approveImage() {
    if (screen == Screen::review && image.file.length)
        start(Screen::installing, installImage);
}

void rejectImage() {
    if (image.source == Path::usb && image.file.length)
        link::reply(false);
}
} // namespace maintenance
