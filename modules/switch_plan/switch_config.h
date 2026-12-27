#pragma once
#include "switch_plan.h"
#include <iosfwd>
#include <nlohmann/json_fwd.hpp>

namespace switch_plan {
// Read the public switch fields of a version 4 document.
// Invalid declarations throw before either output can be produced.
Plan read(std::istream& input);
// Call these separately when other scene fields come from the same file.
nlohmann::json readDocument(std::istream& input, bool jsonc = false);
Plan resolve(const nlohmann::json& doc);
void preview(const Plan& plan, std::ostream& out);
void writeHeader(const Plan& plan, std::ostream& out);
// The same definition can be emitted inside a generated translation unit.
void writeDefinition(const Plan& plan, std::ostream& out);
} // namespace switch_plan
