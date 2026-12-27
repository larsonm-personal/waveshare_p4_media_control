#pragma once
#include "ir_binding.h"
#include <nlohmann/json_fwd.hpp>

namespace ir_button {
Button read(const nlohmann::json& value, const std::string& path);
nlohmann::json write(const Button& button);
bool embedsSignal(const nlohmann::json& action);
} // namespace ir_button
