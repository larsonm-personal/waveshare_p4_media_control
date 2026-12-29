#pragma once
#include "switch_plan.h"
#include <iosfwd>
#include <nlohmann/json_fwd.hpp>

namespace switch_plan {
// Resolve the public switch fields of a version 4 projection. Invalid
// declarations throw before either output can be produced.
Plan resolve(const nlohmann::json& doc);
void preview(const Plan& plan, std::ostream& out);
void writeHeader(const Plan& plan, std::ostream& out);
// The same definition can be emitted inside a generated translation unit.
void writeDefinition(const Plan& plan, std::ostream& out);
} // namespace switch_plan
