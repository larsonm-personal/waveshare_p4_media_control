#pragma once
#include "puck.h"
#include <denon/avr.h>

// Presentation shared by the Windows dashboard and the P4. Neither the
// Denon client nor the dial library depends on the other.
namespace puck {
Face denonFace(const denon::Reading& reading, const Settings& settings = {});
Face denonIdle(const std::string& reason, const Settings& settings = {});
} // namespace puck
