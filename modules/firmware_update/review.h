#pragma once
#include "install.h"
#include <string>

namespace firmware {
enum class Source { lan, usb, drive };
const char* name(Source source);

// Prepared on the device at the end of a transfer. A Review can only
// describe pending bytes. Successful verification is a separate event.
struct Review {
    static constexpr const char* product = "Media puck";
    Source source{};
    Identity current{};
    Offer file{};

    std::string sha256() const;
    std::string json() const;
};
} // namespace firmware
