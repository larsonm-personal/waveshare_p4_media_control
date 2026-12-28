#pragma once
#include "discovery.h"
#include "switch_links.h"
#include "access_token.h"
#include <optional>
#include <functional>

namespace ha_enrollment {

// The drive and HTTPS listener take turns owning one session. Both submit the
// same proposal to the dial. Credentials never travel with a proposal.
class Enrollment {
public:
    using Local = std::function<bool(const std::string&)>;
    explicit Enrollment(Lookup lookup, Local local = {}) : lookup(lookup), local(std::move(local)) {}
    bool connect(std::string address, std::string_view supplied, bool allowHttp, const char*& error);
    const std::string& serverOrigin() const { return origin; }
    const std::vector<Switch>& available() const { return choices; }
    bool refresh();
    Enrollment(const Enrollment&) = delete;
    ~Enrollment() { discard(); }
    std::string describe(const Roles& roles);
    bool check(std::string& input, std::string& response);
    bool stage(const Roles& roles, const std::string& input, std::string& proposal) const;
    const char* stageFiles(const Roles& roles, const std::string& file, const std::string& entry,
                           std::string& proposal);
    bool apply(const std::string& proposal);
    void discard();

private:
    bool select(const Roles& roles, const nlohmann::json& doc, std::string& proposal) const;
    Lookup lookup;
    Local local;
    std::string origin;
    TokenBuffer token{};
    std::vector<Switch> choices;
};

// This is the only projection of a stored account for either settings editor.
nlohmann::json configuration(const Roles& roles, bool blank = false);

// The request worker takes one snapshot of the approved origin and map.
// A token is unsealed only for an individual request to that same origin.
struct SwitchAccount {
    std::string origin, sealed;
    std::vector<std::string> entities;
    SceneLinks lighting;
    bool unlock(TokenBuffer& token) const;
};
std::optional<SwitchAccount> switchAccount(const Roles& roles);
} // namespace ha_enrollment
