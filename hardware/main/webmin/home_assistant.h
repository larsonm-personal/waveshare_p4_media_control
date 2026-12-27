#pragma once
#include <switch_links.h>

namespace maintenance::webmin {
// Read-only setup requests. No staged token or draft assignments are used.
std::string searchHomeAssistant();
std::string checkLinks(const ha_enrollment::Roles& roles);
} // namespace maintenance::webmin
