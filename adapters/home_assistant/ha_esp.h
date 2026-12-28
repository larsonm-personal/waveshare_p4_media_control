#pragma once
#include <enrollment.h>
#include <ha_observer.h>
#include <ha_https.h>

namespace ha {
// Blocking ESP-IDF transport. A setup check can only read assigned entities.
class SwitchReader {
public:
    explicit SwitchReader(const ha_enrollment::SwitchAccount& account, const char* ca = nullptr)
        : account(account), connection(account.origin, ca) {}
    Reply read(const std::string& entity);
    void disconnect() { connection.close(); }

protected:
    bool linked(const std::string& entity) const;
    ha_enrollment::https::Response call(const std::string& path, const std::string& body = {});
    const ha_enrollment::SwitchAccount& account;

private:
    ha_enrollment::https::Connection connection;
};

// Only the explicitly enabled scene worker gets a client with service calls.
class SwitchClient : public SwitchReader {
public:
    using SwitchReader::SwitchReader;
    Reply write(const std::string& entity, bool on);
    // One call only. A transient failure leaves activation uncertain.
    Outcome activateScene(const std::string& role);
    Outcome sendIr(const std::string& entity, const std::string& group, const std::string& key);
    ha_enrollment::https::Response commands(const std::string& entity);

private:
    Reply service(const std::string& path, const std::string& entity);
};
} // namespace ha
