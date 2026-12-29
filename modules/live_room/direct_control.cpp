#include "direct_control.h"
#include <stdexcept>

namespace live_room {
using namespace puck;
using Json = nlohmann::json;

std::string DirectControl::Binding::description() const {
    if (level)
        return std::string("Denon compression ") + denon::name(*level);
    return "HA " + role + (on ? " on" : " off");
}

void DirectControl::step(PkDirect request, Millis now) {
    request.limit = limit;
    request.timeout = timeout;
    PkDirectReport next{};
    if (session.exchange(PK_EVENT_DIRECT, now, request, next) != PK_STATUS_OK)
        throw std::invalid_argument("Invalid equipment observation");
    status = next;
}

void DirectControl::configure(const av::Policy& timing, Millis now) {
    limit = timing.maxAttempts;
    timeout = timing.timeout;
    PkDirect request{};
    request.event = PK_BUTTON_RESET;
    step(request, now);
    active = {};
    linked.clear();
    lighting.clear();
}

sim::ButtonFeedback DirectControl::feedback() const {
    std::string_view notice;
    if (status.lights_notice)
        notice = lightNotice;
    else if (status.notice)
        notice = compressionNotice;
    return {linked, light() != 0, notice};
}

void DirectControl::show(const Face& face, Json& pending) const {
    if (face.onRing() && status.lights_notice)
        pending["notice_ms"] = status.lights_notice;
    if (face.onRing() && !pending.contains("notice_ms") && status.notice)
        pending["notice_ms"] = status.notice;
}

void DirectControl::stopped(Millis now, const Log& log, const std::string& why) const {
    log.line(now, active.description() + (active.level ? " cancelled. " : " stopped. ") + why);
}

void DirectControl::cancel(Millis now, const Log& log) {
    PkDirect request{};
    request.event = PK_BUTTON_CANCEL;
    step(request, now);
    if (status.outcome == PK_OUTCOME_CANCELLED)
        stopped(now, log, "Scene selected");
    active = {};
}

void DirectControl::sample(PkDirect& request, const Binding& b, const sim::ButtonState& state, Millis now,
                           std::string& blocked) const {
    if (!b.level) {
        const auto& seen = state.seen.outlet(b.slot);
        request.started = seen.started().value_or(0);
        request.source = assistantSource;
        const auto power = seen.at(now);
        if (power != av::Power::unknown)
            request.sample =
                power == (b.on ? av::Power::on : av::Power::off) ? PK_SAMPLE_MATCHES : PK_SAMPLE_DIFFERENT;
        return;
    }
    request.source = avrSource;
    request.started = signalAt.value_or(now);
    const auto* current = state.receiver;
    if (!current || !current->signal)
        return;
    abi::Evaluation<1> evaluation;
    if (abi::evaluate(session, current, b.previous ? &*b.previous : nullptr,
                      std::array{abi::option(*b.level)}, evaluation) != PK_STATUS_OK)
        return;
    const auto& verdict = evaluation.verdicts[0];
    if (b.previous && (!evaluation.facts.same_source || !b.previous->signal ||
                       b.previous->signal->codec != current->signal->codec)) {
        request.sample = PK_SAMPLE_CHANGED;
    } else if (const auto reason = abi::view(verdict.blocked); !reason.empty()) {
        blocked = std::string(reason);
        request.sample = PK_SAMPLE_BLOCKED;
    } else if (verdict.known && verdict.matched >= 0) {
        request.sample = verdict.matched ? PK_SAMPLE_MATCHES : PK_SAMPLE_DIFFERENT;
    }
}

void DirectControl::finish(Millis now, const Log& log, const std::string& blocked) {
    switch (status.outcome) {
    case PK_OUTCOME_ALREADY:
    case PK_OUTCOME_CONFIRMED:
    case PK_OUTCOME_TIMEOUT: {
        if (status.outcome == PK_OUTCOME_TIMEOUT && !active.level) {
            stopped(now, log, "Timed out");
            break;
        }
        const char* result = status.outcome == PK_OUTCOME_ALREADY     ? " already set"
                             : status.outcome == PK_OUTCOME_CONFIRMED ? " confirmed"
                                                                      : " timed out";
        if (active.level)
            compressionNotice = std::string("DRC ") + denon::name(*active.level) + result;
        log.line(now, active.description() + result);
        break;
    }
    case PK_OUTCOME_BLOCKED:
        stopped(now, log, blocked);
        break;
    case PK_OUTCOME_REFUSED:
        stopped(now, log, active.level ? "Receiver changed or unavailable" : "Check the link and state");
        break;
    case PK_OUTCOME_CHANGED:
    case PK_OUTCOME_UNAVAILABLE:
        stopped(now, log, active.level ? "Source changed or unavailable" : "Unavailable");
        break;
    default:
        return;
    }
    active = {};
}

void DirectControl::sent(Millis now, const Log& log, bool lost, uint32_t attempt) const {
    std::string prefix;
    if (attempt > 1)
        prefix = "Retry " + std::to_string(attempt - 1) + "/" + std::to_string(limit - 1) + ". ";
    log.line(now, prefix + "Sent " + active.description() + " via " +
                      (active.level ? "Denon HTTP" : "Home Assistant") + (lost ? ". Reply lost" : "") +
                      (active.level ? ". Check within " + std::to_string(timeout) + " ms" : ""));
}

bool DirectControl::update(const sim::Selection& choice, const sim::ButtonState& state, const Json& data,
                           Json& pending, Millis now, const Log& log) {
    bool satisfied = false;
    if (light()) {
        const auto receipt = data.value("lighting_result", "");
        PkDirect request{};
        request.source = assistantSource;
        request.event = !data.contains("lighting_result") ? PK_BUTTON_LIGHT_TICK
                        : receipt == "accepted"           ? PK_BUTTON_ACCEPTED
                        : receipt == "refused"            ? PK_BUTTON_DENIED
                                                          : PK_BUTTON_LOST;
        if (request.event != PK_BUTTON_LIGHT_TICK)
            request.operation = data.value("lighting_id", light());
        step(request, now);
        if (status.outcome != PK_OUTCOME_IGNORED) {
            const char* result = status.outcome == PK_OUTCOME_ACCEPTED ? "accepted"
                                 : status.outcome == PK_OUTCOME_DENIED ? "refused"
                                                                       : "uncertain";
            log.line(now, "HA lighting scene " + lighting + " " + result +
                              (status.outcome == PK_OUTCOME_LOST ? ". No retry" : ""));
            lightNotice = std::string("Lights ") + result;
            lighting.clear();
        }
    }
    auto run = [&](uint32_t event, Binding* selected = nullptr) {
        PkDirect request{};
        std::string blocked;
        request.event = event;
        request.available = !pending.contains("action");
        const bool receipt = event == PK_BUTTON_SENT || event == PK_BUTTON_UNCERTAIN ||
                             event == PK_BUTTON_REFUSED || event == PK_BUTTON_CHECKED;
        if (receipt)
            request.operation = data.value("direct_id", operation());
        if (selected) {
            request.goal = selected->level ? PK_GOAL_COMPRESSION : PK_GOAL_OUTLET;
            request.target = selected->level ? static_cast<uint32_t>(*selected->level)
                                             : static_cast<uint32_t>(selected->slot);
            request.on = selected->on;
        }
        if (selected || busy())
            sample(request, selected ? *selected : active, state, now, blocked);
        const auto previousAttempt = status.attempt;
        step(request, now);
        if (status.outcome == PK_OUTCOME_IGNORED)
            return;
        if (status.replaced)
            stopped(now, log, "New target");
        if (status.selected) {
            active = std::move(*selected);
            if (active.level)
                active.previous = *state.receiver;
        }
        if (event == PK_BUTTON_SENT || event == PK_BUTTON_UNCERTAIN) {
            sent(now, log, event == PK_BUTTON_UNCERTAIN, previousAttempt);
        }
        satisfied |=
            active.level && (status.outcome == PK_OUTCOME_ALREADY || status.outcome == PK_OUTCOME_CONFIRMED);
        finish(now, log, blocked);
        if (status.effect == PK_DISPATCH_CHECK)
            pending["action"] = {{"device", "home_assistant"}, {"key", "check"}, {"target", active.role}};
        else if (status.effect == PK_DISPATCH_WRITE) {
            if (active.level)
                pending["action"] = {
                    {"device", "denon"}, {"key", "compression"}, {"value", denon::name(*active.level)}};
            else
                pending["action"] = {{"device", "home_assistant"},
                                     {"key", "switch"},
                                     {"target", active.role},
                                     {"value", active.on ? "on" : "off"}};
        }
    };
    const auto* field = active.level ? "delivery" : "accessory";
    if (busy() && data.contains(field)) {
        const auto& receipt = data.at(field);
        if (receipt == "checked" && !active.level)
            run(PK_BUTTON_CHECKED);
        else if (receipt == "sent")
            run(PK_BUTTON_SENT);
        else if (receipt == "uncertain")
            run(PK_BUTTON_UNCERTAIN);
        else if (receipt == "blocked")
            run(PK_BUTTON_REFUSED);
        else if (receipt != "unchanged")
            throw std::invalid_argument("delivery");
    }
    if (const auto* scene = std::get_if<equipment_button::LightingScene>(&choice.command)) {
        PkDirect request{};
        request.source = assistantSource;
        request.event = PK_BUTTON_LIGHT;
        request.available = !pending.contains("action");
        step(request, now);
        if (status.effect == PK_DISPATCH_ACTIVATE) {
            lighting = scene->target;
            log.line(now, "Request HA lighting scene " + lighting);
            pending["action"] = {
                {"device", "home_assistant"}, {"key", "activate_scene"}, {"target", lighting}};
        }
    } else if (const auto* action = std::get_if<equipment_button::Accessory>(&choice.command)) {
        Binding b;
        b.slot = choice.slot;
        b.role = action->target;
        b.on = action->on;
        run(PK_BUTTON_SELECT, &b);
    } else if (const auto* level = std::get_if<denon::Compression>(&choice.command)) {
        Binding b;
        b.level = *level;
        run(PK_BUTTON_SELECT, &b);
    }
    if (busy() || status.notice || status.lights_notice)
        run(data.value("retry", false) ? PK_BUTTON_RETRY : PK_BUTTON_OBSERVE);
    if (status.scheduled)
        pending["check_ms"] = status.wait;
    return satisfied;
}
} // namespace live_room
