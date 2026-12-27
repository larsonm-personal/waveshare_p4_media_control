#pragma once
#include <denon/avr.h>

// Synthetic receiver and real EspReader on the chip's own TCP loopback.
// One worker owns the HTTP handle. The UI starts one read and polls for it.
namespace trial {
enum class Reply { disc, large, player, standby, hold, slow, slowSignal, change, lost, timeout };
struct Response {
    bool held{}, complete{};
    std::optional<denon::Reading> reading;
};

std::optional<Reply> request(const char* line);
void startReceiver();
// The RAM fixture takes one combined sample per command. The board reads
// the zone and diagnostics separately, keeping the server state between polls.
void requestRead(Reply reply);
void requestPoll(std::optional<Reply> reply, std::optional<denon::Zone> details);
void releaseReply();
Response pollReceiver();
} // namespace trial
