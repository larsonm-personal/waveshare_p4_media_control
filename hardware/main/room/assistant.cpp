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
    Time pollAt{};
    // Update one public slot in place. Keep the other roles' original
    // receipt times, including when an explicit request interrupts a poll.
    bool read(Observation& sample, size_t slot) {
        const auto& role = roles.switches[slot].id;
        const auto& id = links.at(role).get_ref<const std::string&>();
        const auto started = nowMs();
        const auto reply = client->read(id);
        sample.received = nowMs();
        const auto& value = reply.value.state;
        const bool ok = reply.outcome == ha::Outcome::ok && (value == "on" || value == "off");
        const auto power = !ok ? PK_POWER_UNKNOWN : value == "on" ? PK_POWER_ON : PK_POWER_OFF;
        auto& all = sample.switches;
        auto it = std::lower_bound(all.begin(), all.end(), slot,
                                   [](const auto& x, size_t n) { return x.slot < n; });
        if (it == all.end() || it->slot != slot)
            it = all.emplace(it);
        *it = {0, started, sample.received, uint32_t(slot), power};
        sample.value[role] = {{"state", ok ? value : "unavailable"}};
        if (reply.outcome == ha::Outcome::stopSession || reply.outcome == ha::Outcome::retry) {
            pollAt = reply.outcome == ha::Outcome::stopSession ? 0 : sample.received + 8000;
            return false;
        }
        return true;
    }

    void observe(Observation& sample) {
        sample.sampled = nowMs();
        sample.keys = Json::array();
        for (const auto& [role, id] : account->lighting)
            sample.keys.push_back(role);
        for (size_t slot = 0; slot < roles.switches.size(); ++slot) {
            if (cancelled())
                return;
            if (waiting()) {
                pollAt = nowMs();
                return;
            }
            if (links.contains(roles.switches[slot].id) && !read(sample, slot))
                return;
        }
        pollAt = nowMs() + 2500;
    }

    void targeted(Observation& sample, const std::string& role) {
        for (size_t slot = 0; slot < roles.switches.size(); ++slot) {
            if (roles.switches[slot].id != role || !links.contains(role))
                continue;
            sample.sampled = nowMs();
            if (read(sample, slot) && !pollAt)
                pollAt = nowMs() + 2500;
            return;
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
        pollAt = 0;
        links.clear();
        if (config.empty())
            return;
        account = enroll::switchAccount(roles);
        if (!account || account->origin != config.at("origin").get<std::string>())
            return;
        links = config.at("switches");
        client = std::make_unique<ha::SwitchClient>(*account);
        pollAt = nowMs();
    }
    unsigned period() const override {
        const auto now = nowMs();
        return !pollAt ? 0 : now >= pollAt ? 1 : unsigned(pollAt - now);
    }
    Response run(const Job& job, Observation& sample) override {
        Response result;
        if (!client) {
            if (job.op == Op::catalog)
                result.error = "Connect Home Assistant first.";
            return result;
        }
        if (job.op == Op::catalog)
            return catalog(job.data);
        if (job.op == Op::send || job.op == Op::guard) {
            if (cancelled() || (job.expires && nowMs() >= job.expires))
                return result;
            if (job.op == Op::guard) {
                targeted(sample, job.data.at("target").get_ref<const std::string&>());
                result.delivery = "checked";
            } else {
                result = press(job.data);
                if (!cancelled() && !job.data.contains("destination") &&
                    (job.data.at("key") == "switch" || job.data.at("key") == "check"))
                    targeted(sample, job.data.at("target").get_ref<const std::string&>());
            }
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
    uint64_t generation;
    Roles roles;
    explicit Enrollment(Room& room)
        : session(lookup, [&room](const auto& host) { return room.local(host); }),
          generation(room.settings.generation), roles(room.settings.roles()) {}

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

uint32_t Room::service(Link& link, Job& job) {
    if (!link.linked() || !stillCurrent(job.sources))
        return PK_GATE_REFUSE;
    const auto& role = job.data.at("target").get_ref<const std::string&>();
    const auto& key = job.data.at("key");
    PkService query{};
    query.operation = job.direct;
    query.issued = job.issued;
    query.expires = job.expires;
    query.origin = !job.scene ? PK_ORIGIN_DIRECT : job.op == Op::guard ? PK_ORIGIN_GUARDED : PK_ORIGIN_SCENE;
    if (job.op != Op::guard) {
        job.sources[3] = link.worker.linkPin();
        job.sources[4] = {&controlGeneration, controlGeneration.load()};
    }
    query.source = job.sources[3].seen;
    if (key == "activate_scene") {
        query.service = PK_SERVICE_ACTIVATE;
        if (link.config.at("lighting_scenes").contains(role))
            query.binding = PK_BINDING_SCENE;
    } else {
        const auto& links = link.config.at("switches");
        if (!links.contains(role))
            return PK_GATE_REFUSE;
        const auto& entity = links.at(role).get_ref<const std::string&>();
        query.binding = entity.starts_with("light.")    ? PK_BINDING_LIGHT
                        : entity.starts_with("switch.") ? PK_BINDING_SWITCH
                                                        : PK_BINDING_ABSENT;
        const auto& slots = settings.roles().switches;
        const auto it = std::find_if(slots.begin(), slots.end(), [&](const auto& s) { return s.id == role; });
        if (it == slots.end())
            return PK_GATE_REFUSE;
        query.slot = uint32_t(it - slots.begin());
        if (key == "check")
            query.service = PK_SERVICE_CHECK;
        else if (key == "switch") {
            const auto& value = job.data.at("value");
            if (value != "on" && value != "off")
                return PK_GATE_REFUSE;
            query.service = value == "on" ? PK_SERVICE_ON : PK_SERVICE_OFF;
            if (query.origin != PK_ORIGIN_SCENE) {
                for (const auto& seen : link.sample.switches)
                    if (seen.slot == query.slot)
                        query.seen = seen;
                if (!query.seen.source)
                    return PK_GATE_REFUSE;
            }
        } else
            return PK_GATE_REFUSE;
    }
    return dial->service(query, nowMs());
}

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
    if (!edit || edit->owner != browser.id || edit->attempt != id || edit->generation != settings.generation)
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
