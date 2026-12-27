#pragma once
#include <enrollment.h>

namespace maintenance::account {
// A locally selected transport owns this session until review or cancellation.
extern ha_enrollment::Enrollment session;
bool apply(const std::string& proposal);
void review(const std::string& proposal);
} // namespace maintenance::account
