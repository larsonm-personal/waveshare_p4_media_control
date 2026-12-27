#pragma once
#include "settings.h"

namespace wifi_settings {
// Call only while the puck owns the mounted filesystem. With no destination,
// discard any interrupted edit before sharing the drive with the next PC.
// After a clean eject, read the edit into RAM and put back the blank form.
// A blank or missing form leaves the proposal empty. No NVS writes here.
const char* resetEntry(const char* path, Settings* proposal = nullptr);
} // namespace wifi_settings
