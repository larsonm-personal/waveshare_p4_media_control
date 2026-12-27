#pragma once
#include <string>
#include <esp_http_client.h>

namespace ha_enrollment::https {
struct Response {
    int status = 0; // Zero for transport errors and incomplete 200 responses.
    std::string body;
};
// ESP-IDF only. A nonempty JSON body selects POST. The caller supplies a
// validated HTTPS origin and a fixed path, never a server-provided URL.
class Connection {
public:
    Connection(const std::string& origin, const char* ca) : origin(origin), ca(ca) {}
    Connection(const Connection&) = delete;
    ~Connection() { close(); }
    Response request(const std::string& path, const char* token, size_t limit,
                     const std::string& payload = {});
    void close();

private:
    bool open(const std::string& path);
    const std::string origin;
    const char* ca;
    esp_http_client_handle_t client = nullptr;
};
} // namespace ha_enrollment::https
