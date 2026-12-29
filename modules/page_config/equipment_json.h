#pragma once
#include "equipment_button.h"
#include <denon/avr.h>
#include <nlohmann/json_fwd.hpp>

// The same definition can be used without a particular page or slot.
namespace equipment_button {
nlohmann::json write(const Button& button);
void appendChoices(nlohmann::json& options);
// An assigned receiver may have no current reading.
nlohmann::json describeDenon(bool configured, const denon::Reading* reading);
} // namespace equipment_button
