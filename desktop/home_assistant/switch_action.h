#pragma once
#include "home_assistant.h"
#include <home_assistant/ha_switches.h>
#include <functional>

namespace sim {
// One blocking service call. Only a separate state read can confirm it.
// onSent runs synchronously after dispatch, even if the reply is lost.
ha::Outcome sendSwitch(const Server& server, const ha::SwitchAction& action,
                       const std::function<void()>& onSent = {});
} // namespace sim
