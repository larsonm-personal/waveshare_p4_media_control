#include "room.h"
#include <switch_links.h>
#include <esp_random.h>
#include <ctime>

namespace live_room {
namespace {
Json publicAudio(const Json& d, const std::string& session) {
    const auto& s = d.at("signal");
    Json fields = Json::object();
    for (auto key : {"channels", "hdmi_in", "hdr_in", "hdmi_out", "hdr_out", "compression", "loudness",
                     "dynamic_eq", "dynamic_volume"}) {
        if (s.contains(key) && !s.at(key).is_null())
            fields[key] = {{"value", s.at(key)}};
        else
            fields[key] = {{"issue", "Not reported"}};
    }
    fields["sound"] = {{"value", d.value("sound", "")}};
    return {{"checked", std::time(nullptr)},
            {"session", session},
            {"model", d.at("model")},
            {"input", d.at("input")},
            {"codec", s.value("codec", "")},
            {"rate", s.value("rate", "")},
            {"compression_limit", d.value("compression_limit", "")},
            {"settings", fields}};
}
Json sources(Json inputs, const Json& scenes) {
    Json rows = Json::array(), other = Json::array();
    for (const auto& scene : scenes) {
        auto input = scene.value("input", "");
        Json row = {{"label", scene.at("label")}, {"input", input}};
        for (auto& [id, item] : inputs.items()) {
            if (denon::inputFromName(id) && denon::inputFromName(input) == denon::inputFromName(id)) {
                row["reported"] = item;
                item["used"] = true;
            }
        }
        rows.push_back(std::move(row));
    }
    for (auto& [id, item] : inputs.items()) {
        if (item.contains("used"))
            continue;
        item["source"] = id;
        other.push_back(item);
    }
    return {{"scenes", rows}, {"other", other}, {"checked", std::time(nullptr)}};
}
} // namespace

// Reconfiguring a worker invalidates its in-flight result. Local pairing and
// USB approval use their own lifetime and have no browser owner.
void Room::cancelAttempt() {
    if (attempt && !attempt->complete)
        dial->review({0, 0, attempt->approval, PK_REVIEW_CANCEL, 0}, nowMs());
    attempt.reset();
}
void Room::expireAttempt() {
    auto& request = *attempt;
    dial->review({0, 0, request.approval, PK_REVIEW_CANCEL, 0}, nowMs());
    request.complete = true;
    request.error = "Pairing timed out.";
    if (request.device == "home_assistant")
        enrollment.reset();
    bind(request.device);
    if (request.onDial || request.op == Op::usb) {
        if (request.op == Op::usb)
            settings.warning = request.error;
        else
            pending["pairing"] = {{"error", request.error}};
        attempt.reset();
    }
}
void Room::endSetup() {
    if (setupOwner.empty())
        return;
    if (candidateWindow == setupId) {
        candidates.clear();
        candidateWindow = 0;
    }
    if (attempt && attempt->owner == setupOwner) {
        if (attempt->onDial)
            pending["pairing"] = {{"error", "Setup closed. Search again."}};
        if (!attempt->complete)
            bind(attempt->device);
        cancelAttempt();
    }
    dial->review({setupId, 0, 0, PK_REVIEW_CLOSE, 0}, nowMs());
    setupId = 0;
    if (shieldPrompt)
        bind("shield");
    enrollment.reset();
    setupOwner.clear();
    ++published;
    setupUntil = 0;
}

// Long operations return a ticket. The HTTP server remains available for
// real-time controls, the status page, other clients and cancellation.
Json Room::begin(const Browser& browser, const std::string& name, Job job) {
    if (!watch)
        throw Problem{"Resume room updates first."};
    if (attempt && !attempt->complete)
        throw Problem{"Finish the current setup or cancel it first.", 409};
    auto it = devices.find(name);
    if (it == devices.end())
        throw Problem{"Device busy or unavailable.", 409};
    const bool read = job.op == Op::inputs || job.op == Op::picture;
    const uint32_t scope = read ? PK_SCOPE_READ : browser.id.empty() ? PK_SCOPE_LOCAL : PK_SCOPE_BROWSER;
    const auto window = scope == PK_SCOPE_BROWSER ? setupId : 0;
    if (scope == PK_SCOPE_BROWSER && (!window || !browser.setup || browser.id != setupOwner))
        throw Problem{"Confirm the Webmin password to change equipment.", 403};
    Attempt next;
    next.device = name;
    next.op = job.op;
    next.owner = browser.id;
    next.scope = scope;
    next.onDial = browser.onDial;
    // The browser sees an independent poll key. The worker returns only the
    // operation number assigned to this configuration and authorization scope.
    next.ticket = std::to_string(esp_random()) + "-" + std::to_string(esp_random());
    const auto grant = dial->review({window, settings.generation, 0, PK_REVIEW_BEGIN, scope}, nowMs());
    if (!grant.operation)
        throw Problem{"Approval expired.", 409};
    next.approval = job.approval = grant.operation;
    next.deadline = job.expires = grant.deadline_ms;
    if (!it->second.worker.submit(std::move(job))) {
        dial->review({0, 0, grant.operation, PK_REVIEW_CANCEL, 0}, nowMs());
        throw Problem{"Device busy or unavailable.", 409};
    }
    if (next.op == Op::startShield)
        shieldPrompt = true;
    attempt = std::move(next);
    return {{"operation", attempt->ticket}};
}
Json Room::poll(const Browser& browser, const Json& form) {
    if (!attempt || attempt->onDial || browser.id != attempt->owner || form.at("ticket") != attempt->ticket)
        throw Problem{"Operation ended.", 409};
    if (!attempt->complete)
        return {{"operation", attempt->ticket}};
    auto done = std::exchange(attempt, {});
    if (!done->error.empty())
        throw Problem{done->error};
    return done->result.is_null() ? state(browser) : std::move(done->result);
}
void Room::received(const std::string& name, Completion& done) {
    if (!attempt || attempt->complete || attempt->device != name || attempt->op != done.job.op ||
        attempt->approval != done.job.approval)
        return;
    auto& request = *attempt;
    auto& reply = done.response;
    const auto window = request.scope == PK_SCOPE_BROWSER ? setupId : 0;
    if (request.scope == PK_SCOPE_BROWSER && (!window || request.owner != setupOwner)) {
        expireAttempt();
        return;
    }
    const auto grant = dial->review(
        {window, settings.generation, request.approval, PK_REVIEW_FINISH, request.scope}, nowMs());
    request.complete = true;
    if (grant.operation != request.approval) {
        request.error = "Approval expired. Check settings and try again.";
        if (name == "home_assistant")
            enrollment.reset();
        bind(name);
    } else
        request.error = reply.error;
    if (request.error.empty()) {
        try {
            if (done.job.op == Op::assign || done.job.op == Op::usb) {
                if (reply.commit) {
                    if (!reply.commit())
                        throw std::runtime_error("Could not save HA");
                    saveAssistant();
                }
            } else if (done.job.op == Op::pair) {
                if (reply.save.empty())
                    throw std::runtime_error("Empty approval");
                const auto previous = settings.saved.get(name.c_str());
                if (name == "denon" && !previous.empty() && previous != reply.save) {
                    auto wheel = settings.wheel;
                    wheel["volume_ceiling_db"] = nullptr;
                    settings.apply(std::move(wheel));
                    configure();
                }
                if (!settings.saved.save(name.c_str(), std::move(reply.save)))
                    throw std::runtime_error("Cannot save");
                Media::sync();
                settings.changed();
                bind(name);
            } else if (done.job.op == Op::inputs) {
                if (reply.value.empty())
                    request.error = "Receiver did not return its input list.";
                else
                    request.result = sources(std::move(reply.value), settings.wheel.at("scenes"));
            } else if (done.job.op == Op::picture) {
                const auto zone = readings.value("denon", Json::object());
                request.result = {{"tv", reply.value.at("source")},
                                  {"receiver", {{"input", zone.value("input", "")}}},
                                  {"settings", reply.value.at("settings")},
                                  {"session", settings.revision},
                                  {"checked", std::time(nullptr)}};
            } else
                request.result = std::move(reply.value);
        } catch (const std::exception&) {
            request.error = "Could not finish device setup.";
        }
    }
    if (done.job.op == Op::usb) {
        if (!request.error.empty())
            settings.warning = request.error;
        attempt.reset();
        return;
    }
    if (request.onDial) {
        if (!request.error.empty())
            pending["pairing"] = {{"error", request.error}};
        else if (done.job.op == Op::discover) {
            candidateBase = settings.generation;
            candidateWindow = window;
            auto matches = Json::array();
            for (const auto& row : request.result.at("devices")) {
                auto id = std::to_string(esp_random());
                auto host = row.at("host").get<std::string>();
                matches.push_back({{"id", id},
                                   {"label", row.at("name")},
                                   {"note", "IP ending in " + host.substr(host.rfind('.'))}});
                candidates[id] = row;
            }
            pending["pairing"] = {{"matches", std::move(matches)}};
        } else
            pending["pairing"] = {{"saved", true}};
        attempt.reset();
    }
}

void Room::pairing(const Json& request, bool browser) {
    timing::Span pair("pair");
    const auto op = request.at("op").get<std::string>();
    if (op == "cancel") {
        candidates.clear();
        pending.erase("pairing");
        if (attempt && attempt->onDial) {
            bind(attempt->device);
            cancelAttempt();
        }
        return;
    }
    const auto device = request.at("device").get<std::string>();
    if (op == "form") {
        openForm = device;
        return;
    }
    // Both the local screen and Webmin reuse the same verification path.
    // Keep addresses on the device. Replacing a link needs the full form.
    try {
        // Remote gestures on the dial keep the authenticated window that
        // issued them. Only a physical approval has an independent lifetime.
        if (browser && (!setupId || controlBrowser != setupOwner))
            throw Problem{"Unlock setup first.", 403};
        Browser dialUser{browser ? controlBrowser : std::string{}, true, true};
        if (op == "find") {
            candidates.clear();
            settingsApi(dialUser, "discover", request, true);
        } else {
            const auto id = request.at("id").get<std::string>();
            auto choice = candidates.extract(id);
            if (choice.empty() || choice.mapped().at("device") != device ||
                candidateBase != settings.generation || (candidateWindow && candidateWindow != setupId))
                throw Problem{"Search again."};
            const auto old = settings.saved.get(device.c_str()).value("host", "");
            if (!old.empty() && choice.mapped().at("host") != old)
                throw Problem{"Review change in Webmin."};
            settingsApi(dialUser, device, choice.mapped(), true);
        }
    } catch (const Problem& problem) {
        pending["pairing"] = {{"error", problem.message}};
    }
}

Json Room::settingsApi(const Browser& browser, const std::string& action, const Json& form, bool post) {
    if (!post)
        throw Problem{"Unknown Webmin page.", 404};
    if (action == "scene-inputs") {
        Job job;
        job.op = Op::inputs;
        return begin(browser, "denon", std::move(job));
    }
    if (action == "picture") {
        Job job;
        job.op = Op::picture;
        job.data = {{"group", form.at("group")}};
        return begin(browser, "tv", std::move(job));
    }
    if (action == "denon-audio") {
        if (!readings.contains("denon") || !readings.at("denon").contains("signal"))
            throw Problem{"No active receiver signal."};
        return publicAudio(readings.at("denon"), settings.revision);
    }
    if (!browser.setup)
        throw Problem{"Confirm the Webmin password to change equipment.", 403};
    if (action == "ir-destinations" || action == "ir-commands") {
        Job job;
        job.op = Op::catalog;
        if (action == "ir-commands") {
            auto entity = form.at("entity_id").get<std::string>();
            if (!entity.starts_with("infrared.") || !ha_enrollment::validRemoteId(entity))
                throw Problem{"Select a Home Assistant infrared emitter."};
            job.data["entity_id"] = std::move(entity);
        }
        return begin(browser, "home_assistant", std::move(job));
    }
    if (action == "remote-settings") {
        if (form.empty()) {
            auto menu = settings.remoteMenu();
            menu["tv_inputs"] = devices.at("tv").sample.inputs;
            return menu;
        }
        if (sceneRun || retryAt || dial->directTicket() || dial->lightTicket())
            throw Problem{"Wait for the current action to finish.", 409};
        if (!settings.editRemotes(form))
            throw Problem{"Reopen Remote layouts to see the latest changes.", 409};
        configure();
        return state(browser);
    }
    if (action == "discover") {
        const auto kind = form.at("device").get<std::string>();
        if (kind != "all" && kind != "denon" && kind != "tv" && kind != "shield" && kind != "home_assistant")
            throw Problem{"Unknown device type."};
        Job job;
        job.op = Op::discover;
        job.data = {{"device", kind}};
        return begin(browser, "discovery", std::move(job));
    }
    if (action == "switches" || action == "check-links" || action == "assign" ||
        (action == "forget" && form.value("device", "") == "home_assistant"))
        return assistantSetup(browser, action, form);
    if (action == "cancel-pairing") {
        if (form.value("device", "") == "home_assistant")
            enrollment.reset();
        const auto device = form.value("device", "");
        if (attempt && attempt->owner == browser.id && attempt->device == device) {
            if (!attempt->complete)
                bind(device);
            cancelAttempt();
        }
        if (device == "shield" && shieldPrompt)
            bind("shield");
        return Json::object();
    }
    if (action == "denon" || action == "tv" || action == "shield-start" || action == "shield") {
        const auto device = action == "shield-start" ? std::string("shield") : action;
        const auto address = form.at("host").get<std::string>();
        if (!local(address))
            throw Problem{"Enter the device IPv4 address on the current Wi-Fi."};
        const auto old = settings.saved.get(device.c_str()).value("host", "");
        if (!old.empty() && old != address && form.value("replace", "") != old)
            throw Problem{"Confirm the saved address before replacing it.", 409};
        Job job;
        job.op = Op::pair;
        job.data = {{"host", address}};
        if (action == "denon") {
            const auto model = form.at("model").get<std::string>();
            if (model.empty() || model.size() > 80)
                throw Problem{"Enter the receiver model."};
            job.data["model"] = model;
        }
        if (device == "shield") {
            auto id = form.at("attempt").get<std::string>();
            if (id.empty() || id.size() > 64)
                throw Problem{"Request a new code."};
            job.data["configuration"] = settings.generation;
            job.data["owner"] = browser.id;
            job.data["attempt"] = std::move(id);
            if (action == "shield-start")
                job.op = Op::startShield;
            else
                job.data["code"] = form.at("code").get<std::string>();
        }
        return begin(browser, device, std::move(job));
    }
    if (action == "forget") {
        const auto name = form.at("device").get<std::string>();
        if (name == "discovery" || name == "cast" || !devices.contains(name))
            throw Problem{"Unknown equipment."};
        if (name == "denon") {
            auto wheel = settings.wheel;
            wheel["volume_ceiling_db"] = nullptr;
            settings.apply(std::move(wheel));
            configure();
        }
        if (!settings.saved.forget(name.c_str()))
            throw Problem{"Could not clear this connection."};
        bind(name);
        Media::sync();
        settings.changed();
        observe(nowMs());
        advance({{"readings", readings}});
        return state(browser);
    }
    throw Problem{"This control is unavailable.", 404};
}
} // namespace live_room
