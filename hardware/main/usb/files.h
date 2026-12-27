#pragma once
#include <wear_levelling.h>
#include <string>
#include <string_view>

namespace maintenance::drive {
bool readText(const std::string& path, std::string& text, size_t limit);
bool refresh(const std::string& path, std::string_view text, bool locked);
bool makeWritable(wl_handle_t drive, const char* name);
} // namespace maintenance::drive
