#pragma once
#include "scene_config.h"

namespace sim {
void readLegacyButtons(Config& cfg, const Json& doc, const Json& display);
Json migrateScenes(const Json& doc, unsigned version);
} // namespace sim
