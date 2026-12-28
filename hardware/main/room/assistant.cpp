#include "room.h"
#include <account_files.h>
#include <home_assistant/ha_esp.h>
#include <algorithm>
#include <mbedtls/platform_util.h>

namespace live_room {
namespace {
namespace enroll = ha_enrollment;
constexpr char device[] = "home_assistant";
using Roles = enroll::Roles;

// Resolve public role names once per connection. Only this task can call
// HA services. Enrollment and USB review perform reads on this same task.
class Assistant final : public Driver {
    Roles roles;
    std::optional<enroll::SwitchAccount> account;
    std::unique_ptr<ha::SwitchClient> client;
    Json links;
    unsigned delay{};
    void observe(Observation& sample) {
        sample = {};
        sample.sampled = nowMs();
        delay = 2500;
        for (const auto& [role, id] : account->lighting)
            sample.keys.push_back(role);
        for (const auto& [role, id] : links.items()) {
            if (cancelled())
                break;
            const auto reply = client->read(id.get<std::string>());
            const auto& value = reply.value.state;
            const bool ok = reply.outcome == ha::Outcome::ok && (value == "on" || value == "off");
            sample.value[role] = {{"state", ok ? value : "unavailable"}};
            if (reply.outcome == ha::Outcome::stopSession || reply.outcome == ha::Outcome::retry) {
                delay = reply.outcome == ha::Outcome::stopSession ? 0 : 8000;
                break;
            }
        }
    }
    static std::string status(ha::Outcome result) {
        if (result == ha::Outcome::ok)
            return "sent";
        return result == ha::Outcome::retry ? "uncertain" : "blocked";
    }
    Response catalog(const Json& request) {
        Response result;
        if (!request.contains("entity_id")) {
            enroll::TokenBuffer token{};
            if (!account->unlock(token)) {
                result.error = "Check the Home Assistant token.";
                return result;
            }
            const auto list =
                enroll::discover(account->origin, token.data(), nullptr, enroll::Choices::emitters);
            mbedtls_platform_zeroize(token.data(), token.size());
            if (list.error)
                result.error = list.error;
            else
                for (const auto& item : list.switches)
                    result.value[item.id] = {{"label", item.name.empty() ? item.id : item.name},
                                             {"unavailable", item.state == "unavailable"}};
            return result;
        }
        const auto entity = request.at("entity_id").get<std::string>();
        auto [code, body] = client->commands(entity);
        if (code != 200) {
            result.error = code == 400 || code == 404 ? "Install or update puck_ir to list keys."
                                                      : "Check the Home Assistant emitter and access.";
            return result;
        }
        // Never forward HA's unrelated changed states to Webmin.
        auto doc = Json::parse(body, nullptr, false);
        if (!doc.contains("service_response") || !doc.at("service_response").is_object()) {
            result.error = "Home Assistant returned an invalid IR list.";
            return result;
        }
        auto& data = doc.at("service_response");
        if (data.value("error", "") == "no_pack") {
            result.error = "No IR keys are configured for this emitter.";
            return result;
        }
        if (data.value("entity_id", "") != entity || !data.at("devices").is_object() ||
            !data.at("ha_version").is_string() || !data.at("unavailable").is_boolean()) {
            result.error = "Check the configured IR emitter.";
            return result;
        }
        const auto validList = [](const Json& keys) {
            return keys.is_array() &&
                   std::all_of(keys.begin(), keys.end(), [](const Json& key) { return key.is_string(); });
        };
        const auto& lists = data.at("devices");
        if (!std::all_of(lists.begin(), lists.end(), validList)) {
            result.error = "Check the installed IR key names.";
            return result;
        }
        for (auto key : {"entity_id", "devices", "ha_version", "unavailable"})
            result.value[key] = std::move(data.at(key));
        return result;
    }
    Response press(const Json& action) {
        Response result;
        const auto key = action.at("key").get<std::string>();
        const auto role = action.value("target", "");
        if (action.contains("destination")) {
            result.delivery = status(client->sendIr(action.at("destination").get<std::string>(),
                                                    action.at("group").get<std::string>(),
                                                    action.at("command").get<std::string>()));
        } else if (key == "activate_scene") {
            result.delivery = status(client->activateScene(role));
            if (result.delivery == "sent")
                result.delivery = "accepted";
            if (result.delivery == "blocked")
                result.delivery = "refused";
        } else if (links.contains(role)) {
            if (key == "check")
                result.delivery = "checked";
            if (key == "switch") {
                const auto value = action.at("value").get<std::string>();
                if (value == "on" || value == "off")
                    result.delivery =
                        status(client->write(links.at(role).get<std::string>(), value == "on").outcome);
            }
        }
        return result;
    }

public:
    explicit Assistant(Roles roles) : roles(std::move(roles)) {}
    void reset(const Json& config) override {
        client.reset();
        account.reset();
        delay = 0;
        if (config.empty())
            return;
        account = enroll::switchAccount(roles);
        if (!account || account->origin != config.at("origin").get<std::string>())
            return;
        links = config.at("switches");
        client = std::make_unique<ha::SwitchClient>(*account);
    }
    unsigned period() const override { return delay; }
    Response run(const Job& job, Observation& sample) override {
        Response result;
        if (!client) {
            if (job.op == Op::catalog)
                result.error = "Connect Home Assistant first.";
            return result;
        }
        if (job.op == Op::catalog)
            return catalog(job.data);
        if (job.op == Op::send) {
            result = press(job.data);
            if (job.data.contains("destination") || job.data.at("key") == "activate_scene")
                return result;
        }
        if (!cancelled())
            observe(sample);
        return result;
    }
};

enroll::Discovery lookup(const std::string& origin, const char* token) {
    return enroll::discover(origin, token);
}
Json currentLinks(const Roles& roles) {
    auto doc = enroll::configuration(roles);
    if (doc.at("origin") == "")
        return Json::object();
    Json result{
        {"origin", doc.at("origin")}, {"switches", Json::object()}, {"lighting_scenes", Json::object()}};
    for (auto group : {"switches", "lighting_scenes"})
        if (doc.contains(group))
            for (const auto& [role, link] : doc.at(group).items()) {
                const auto& id = link.at("entity_id");
                if (id != "")
                    result[group][role] = id;
            }
    return result;
}
Json proposal(const Json& form) {
    Json links = {{"switches", Json::object()}};
    for (auto group : {"switches", "lighting_scenes"}) {
        if (!form.contains(group))
            continue;
        if (!form.at(group).is_object())
            throw Problem{"Choose Home Assistant links."};
        for (const auto& [role, id] : form.at(group).items())
            links[group][role] = {{"entity_id", id}};
    }
    return links;
}
} // namespace

struct Room::Enrollment {
    enroll::Enrollment session;
    std::string owner, attempt;
    Roles roles;
    explicit Enrollment(Room& room)
        : session(lookup, [&room](const auto& host) { return room.local(host); }),
          roles(room.settings.roles()) {}

    Response match(const Json& form) {
        Response result;
        const char* error = nullptr;
        if (!session.connect(form.at("origin").get<std::string>(),
                             form.at("token").get_ref<const std::string&>(), form.value("allow_http", false),
                             error)) {
            result.error = error ? error : "Check the server address, HTTP consent and token.";
            return result;
        }
        Json choices = Json::object(), assigned = Json::object(), accessories = Json::array();
        for (const auto& item : session.available())
            choices[item.id] = {{"state", item.state}, {"label", item.name.empty() ? item.id : item.name}};
        const auto current = currentLinks(roles);
        if (current.value("origin", "") == session.serverOrigin()) {
            assigned = current.at("switches");
            assigned.update(current.at("lighting_scenes"));
        }
        for (const auto& role : roles.switches)
            if (!role.guarded)
                accessories.push_back(role.id);
        result.value = {{"choices", std::move(choices)},
                        {"assigned", std::move(assigned)},
                        {"lighting", roles.lighting},
                        {"accessories", std::move(accessories)}};
        return result;
    }
};

Json Room::assistantConfig() const {
    auto links = currentLinks(settings.roles());
    const auto address = links.value("origin", "");
    if (address.starts_with("http://") && !local(address.substr(7, address.find(':', 7) - 7)))
        return Json::object();
    return links;
}

void Room::saveAssistant() {
    enrollment.reset();
    Media::sync();
    settings.changed();
    bind(device);
    observe(nowMs());
    pending["readings"] = readings;
    settings.assistantFiles(true);
}
void Room::startAssistant() {
    auto& link = devices[device];
    link.worker.start("HA", std::make_unique<Assistant>(settings.roles()));
    bind(device);
    settings.assistantFiles(false);
    const auto& disk = settings.media.files;
    const auto& file = disk.at(enroll::live);
    const auto& token = disk.at(enroll::tokenFile);
    if (file == enroll::render(settings.roles(), false) && token == enroll::tokenTemplate())
        return;
    Job job;
    job.op = Op::usb;
    job.inspect = [edit = std::make_shared<Enrollment>(*this), file, token] {
        Response result;
        std::string proposal;
        const auto* issue = edit->session.stageFiles(edit->roles, file, token, proposal);
        if (issue)
            result.error = issue;
        else if (!proposal.empty())
            result.commit = [edit, proposal] { return edit->session.apply(proposal); };
        return result;
    };
    begin({}, device, std::move(job));
}

Json Room::assistantSetup(const Browser& browser, const std::string& action, const Json& form) {
    if (action == "forget") {
        if (!enroll::Enrollment(lookup).apply("null"))
            throw Problem{"Cannot remove this account."};
        saveAssistant();
        return state(browser);
    }
    auto origin = form.at("origin").get<std::string>();
    if (origin.ends_with('/'))
        origin.pop_back();
    const auto saved = devices.at(device).config.value("origin", "");
    if (!saved.empty() && saved != origin && form.value("replace", "") != saved)
        throw Problem{"Review the saved server before replacing it.", 409};
    const auto id = form.at("attempt").get<std::string>();
    if (id.empty() || id.size() > 64)
        throw Problem{"Start pairing again."};
    Job job;
    job.op = Op::account;
    if (action == "switches") {
        auto edit = std::make_shared<Enrollment>(*this);
        edit->owner = browser.id;
        edit->attempt = id;
        job.inspect = [edit, form] { return edit->match(form); };
        auto response = begin(browser, device, std::move(job));
        enrollment = std::move(edit);
        return response;
    }
    const auto edit = enrollment;
    if (!edit || edit->owner != browser.id || edit->attempt != id)
        throw Problem{"Start pairing again.", 409};
    const bool save = action == "assign";
    if (save)
        job.op = Op::assign;
    job.inspect = [edit, origin, links = proposal(form), save] {
        Response result;
        if (edit->session.serverOrigin() != origin || !edit->session.refresh()) {
            result.error = "Check the selected server and try again.";
            return result;
        }
        std::string selected;
        if (!edit->session.stage(edit->roles, links.dump(), selected)) {
            result.error = "Check the selected devices in Home Assistant.";
            return result;
        }
        if (save)
            result.commit = [edit, selected] { return edit->session.apply(selected); };
        else {
            Json states = Json::object();
            for (const auto& group : links)
                for (const auto& [role, entry] : group.items())
                    for (const auto& choice : edit->session.available())
                        if (entry.at("entity_id") == choice.id)
                            states[role] = choice.state;
            result.value = {{"states", std::move(states)}};
        }
        return result;
    };
    return begin(browser, device, std::move(job));
}
} // namespace live_room
