#pragma once
#include <string_view>

namespace ota_trial::lan {
// Select peers for the next search. No host network or radio.
bool prepareDiscovery(std::string_view mode);
} // namespace ota_trial::lan
