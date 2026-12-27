// In-browser PC fixture. The separate Python client uses usb_cable.cpp.
// Both send requests to the same firmware::usb::Upload.
#include "host.h"
#include "updates/session.h"
#include <usb_upload.h>
#include <algorithm>
#include <cstdio>

namespace ota_trial {
namespace {
namespace wire = espp::detail::ota_stream;
namespace usb = firmware::usb;

// Split even the header. Neither parser can rely on packet boundaries.
template <class Receive> void packets(firmware::Bytes bytes, Receive receive) {
    for (size_t n = 3; !bytes.empty(); n = 512) {
        const auto packet = bytes.first(std::min(n, bytes.size()));
        receive(packet);
        bytes = bytes.subspan(packet.size());
    }
}

std::optional<wire::Frame> decode(firmware::Bytes bytes) {
    wire::StreamParser parser;
    std::optional<wire::Frame> result;
    packets(bytes, [&](auto packet) {
        for (auto& frame : parser.feed(packet))
            result = std::move(frame);
    });
    if (!result || !result->is_reply())
        return {};
    return result;
}

bool acknowledged(const wire::Frame& frame, size_t count) {
    return frame.module == wire::kModule && wire::MessageType(frame.type) == wire::MessageType::Ok &&
           wire::parse_u32_payload(frame) == count;
}
} // namespace

void usbResult(const File& requestFile, firmware::Bytes bytes, bool accepted) {
    if (accepted && requestFile.fault == Fault::lostFinish) {
        std::printf("OTA USB FINISH lost\n");
        return;
    }
    const auto reply = decode(bytes);
    if (reply && accepted && acknowledged(*reply, requestFile.size))
        std::printf("OTA USB FINISH OK\n");
    else if (reply && !accepted && wire::parse_error(*reply))
        std::printf("OTA USB FINISH rejected\n");
}

bool uploadUsb(File& requestFile, usb::Upload& connection) {
    size_t sent = 0;
    auto send = [&](const std::vector<uint8_t>& request) {
        usb::Reply reply;
        packets(request, [&](auto packet) {
            if (reply.empty())
                reply = connection.receive(packet);
        });
        const auto frame = decode(reply);
        if (connection.problem())
            return requestFile.fail(connection.problem());
        if (!frame)
            return requestFile.fail("No USB reply");
        if (frame->module == usb::reviewModule && frame->type == usb::reviewType) {
            requestFile.pcReply.assign(frame->payload.begin(), frame->payload.end());
            std::printf("OTA USB review received, FINISH pending\n");
            return true;
        }
        return acknowledged(*frame, sent) || requestFile.fail("USB count mismatch");
    };
    if (!send(wire::make_begin(requestFile.declared ? requestFile.declared : requestFile.size)))
        return false;
    while (sent < requestFile.size) {
        auto bytes = readHost(sent, requestFile.size);
        if (bytes.empty())
            return requestFile.fail("USB disconnected");
        // Split the descriptor across DATA frames as well as USB packets.
        if (!sent && bytes.size() > 288) {
            sent += 288;
            if (!send(wire::make_data(bytes.first(288))))
                return false;
            bytes = bytes.subspan(288);
        }
        auto data = wire::make_data(bytes);
        if (requestFile.fault == Fault::packet && sent == 4096)
            data.back() ^= 1;
        sent += bytes.size();
        if (!send(data) || !maintenance::job.progress(sent, requestFile.size))
            return false;
    }
    return send(wire::make_finish()) && !requestFile.pcReply.empty();
}
} // namespace ota_trial
