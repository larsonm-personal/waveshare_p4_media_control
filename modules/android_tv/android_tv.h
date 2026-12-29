#pragma once
#include <stream.h>
#include <functional>
#include <optional>
#include <vector>

namespace android_tv {
// Android TV Remote Service v2 uses length-delimited protobuf on two
// distinct TLS sockets. Only the pairing socket may learn a certificate.
class Channel {
protected:
    lan::Stream tls;
    std::string pending;
    bool send(const std::string& body);
    lan::Read read(std::string& frame, int waitMs);
};

struct Connection {
    lan::Peer peer;
    lan::Identity identity;
};
class Pairing final : private Channel {
public:
    bool start(const std::string& host, const std::string& client, const std::function<bool()>& cancelled);
    std::optional<Connection> finish(std::string_view code);

private:
    Connection connection;
    bool request(unsigned type, std::string_view body, unsigned expected);
};

struct Status {
    std::string model, app;
    std::optional<bool> on;
    unsigned revision = 0;
};

class Remote final : private Channel {
public:
    bool open(Connection& connection);
    void close();
    bool connected() const { return tls.connected(); }
    bool poll();
    const Status& status() const { return current; }
    std::vector<std::string> keys() const;
    enum class Delivery { blocked, sent, uncertain };
    Delivery press(std::string_view action, unsigned revision, const std::function<bool()>& cancelled = {});

private:
    bool receive(std::string_view frame);
    Status current;
    unsigned features = 0;
    uint64_t lastMessage{};
};
} // namespace android_tv
