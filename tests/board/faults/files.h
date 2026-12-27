#pragma once
namespace ota_trial {
enum class Fault {
    none,
    lostReply,
    offline,
    foreignOrigin,
    noGrant,
    noSession,
    replay,
    lostFinish,
    packet,
    extraFile,
    changedFile
};

bool changeSector();
} // namespace ota_trial
