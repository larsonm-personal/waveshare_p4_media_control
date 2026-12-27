#pragma once
#include "review.h"
#include <detail/ota_stream_protocol.hpp>

namespace firmware::usb {
constexpr uint8_t reviewModule = 1, reviewType = 1;
using Reply = std::vector<uint8_t>;

// One owner and one outstanding request. Feed bulk OUT packets on the
// installation worker. Send each nonempty reply on IN before reading more.
// On error, disconnect or timeout the owner must abort the writer.
class Upload {
public:
    explicit Upload(Review& review) : review(review) {}
    Reply receive(Bytes packet);
    size_t length() const { return declared; }
    const char* problem() const { return failure; }
    bool pending() const { return reviewed; }

private:
    Reply reject(const char* reason);
    Review& review;
    espp::detail::ota_stream::StreamParser parser;
    size_t declared{};
    const char* failure{};
    bool reviewed{};
};

// FINISH stays outstanding during local review. Send success only after
// install() selected the new boot slot. A lost reply cannot undo that.
Reply finishReply(bool installed);
} // namespace firmware::usb
