#pragma once
#include <cstdint>
#include <string>

namespace trial {
// Kept by the private host from review through activation. Never serialized
// to the public settings, USB, an editor, or a controller request.
struct WheelApproval {
    uint64_t generation{};
    std::string digest;
    bool empty() const { return digest.empty(); }
    bool operator==(const WheelApproval&) const = default;
};
} // namespace trial
