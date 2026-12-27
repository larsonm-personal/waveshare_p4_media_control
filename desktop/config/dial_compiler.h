#pragma once
#include <filesystem>
#include <iosfwd>

namespace sim {
void compileDial(const std::filesystem::path& source, std::ostream& out);
} // namespace sim
