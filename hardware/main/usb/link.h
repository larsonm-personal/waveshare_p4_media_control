#pragma once
#include "updates/session.h"

namespace maintenance::link {
// Only one of the physical and emulated USB ports is linked into an image.
bool enabled(Path path);
void open(Path path);
void reply(bool installed);
void close();
bool connected();
} // namespace maintenance::link
