#pragma once
#include <discovery.h>
#include <string_view>

namespace ota_trial::lan {
ha_enrollment::Discovery testLookup(const std::string& address, const char* token);

namespace ha_fixture {
constexpr char origin[] = "https://192.0.2.163:8444";
const char* certificate();
bool start(bool enableActions);
// Grant just GET routes during setup and free the server on every exit.
struct ReadOnlyServer {
    explicit ReadOnlyServer(std::string_view address);
    ReadOnlyServer(const ReadOnlyServer&) = delete;
    const char* const error;
    ~ReadOnlyServer();
};
void loseReply();
void delayState();
void revoke();
void rejectLighting();
unsigned states();
void restore(unsigned saved);
} // namespace ha_fixture
} // namespace ota_trial::lan
