#pragma once
#include "updates/session.h"

namespace maintenance::drive {
bool prepare();
Screen eject();
bool stage(firmware::Review& update, Progress& status);
} // namespace maintenance::drive
