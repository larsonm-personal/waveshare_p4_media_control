#pragma once
#include "ir_browser.h"
#include <memory>

namespace sim {
// With no paths the picker uses the fictional handset exercise.
std::unique_ptr<RemoteMenu> guidedRemotes(const std::filesystem::path& database = {},
                                          const std::filesystem::path& library = {});
} // namespace sim
