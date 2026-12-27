#pragma once
#include <string>

namespace ota_trial::lan {
// All endpoints and credentials here are ESP-EMU fixtures.
constexpr char origin[] = "https://127.0.0.1:8443";
enum class Client { admin, typed, webTest, wrongPassword, guest4, guest6, mappedGuest };

bool open(const std::string& css);
bool prepareLoopback();
void simulatePeer(Client client);
} // namespace ota_trial::lan
