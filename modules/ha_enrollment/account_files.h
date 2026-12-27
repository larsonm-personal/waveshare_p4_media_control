#pragma once
#include "enrollment.h"
#include "account_document.h"
#include <entry_file.h>

namespace ha_enrollment {
std::string render(const Roles& roles, bool blank);
const char* resetToken(const char* path, device_secret::Entry* edit = nullptr);
} // namespace ha_enrollment
