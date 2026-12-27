#pragma once
#include "updates/session.h"
#include <entry_file.h>
#include <wear_levelling.h>

namespace maintenance::drive {
enum class Edit { none, unchanged, wifi, settings };
bool publishWheel(Progress& status, wl_handle_t drive);
bool reviewWheel(Progress& status, wl_handle_t drive, Edit& edit, const device_secret::Entry& token);
} // namespace maintenance::drive
