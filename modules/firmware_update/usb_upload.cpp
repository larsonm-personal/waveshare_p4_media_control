#include "usb_upload.h"

namespace firmware::usb {
namespace wire = espp::detail::ota_stream;
using Message = wire::MessageType;

Reply Upload::reject(const char* reason) {
    failure = reason;
    return wire::make_error(1, reason);
}

Reply Upload::receive(Bytes packet) {
    if (failure || reviewed)
        return reject("USB session closed");
    auto frames = parser.feed(packet);
    if (parser.dropped_bytes())
        return reject("USB frame rejected");
    if (frames.empty())
        return {};
    const auto& frame = frames.front();
    if (frames.size() != 1 || parser.buffered() || frame.is_reply() || frame.module != wire::kModule)
        return reject("USB frame rejected");

    switch (Message(frame.type)) {
    case Message::Begin:
        if (declared)
            return reject("Already receiving");
        declared = wire::parse_u32_payload(frame).value_or(0);
        if (!begin(declared))
            return reject(error());
        break;
    case Message::Data:
        if (!declared || frame.payload.empty())
            return reject("Unexpected data");
        if (!write(frame.payload))
            return reject(error());
        break;
    case Message::Finish: {
        if (!declared || !frame.payload.empty())
            return reject("Unexpected finish");
        if (!complete(review.file))
            return reject(error());
        const auto body = review.json();
        if (body.empty() || body.size() > wire::kMaxPayloadSize)
            return reject("Review unavailable");
        reviewed = true;
        return espp::stream_frame::build_frame(true, reviewModule, reviewType,
                                               {reinterpret_cast<const uint8_t*>(body.data()), body.size()});
    }
    case Message::Abort:
        return reject("Transfer cancelled");
    default:
        // Boot confirmation and rollback are device decisions.
        return reject("Unsupported USB command");
    }
    return wire::make_ok(received());
}

Reply finishReply(bool installed) {
    return installed ? wire::make_ok(received()) : wire::make_error(1, "Installation stopped");
}
} // namespace firmware::usb
