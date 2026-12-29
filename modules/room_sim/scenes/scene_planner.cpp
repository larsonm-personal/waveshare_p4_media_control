#include "scene_planner.h"
#include "scene_run.h"
#include <puck_session.hpp>
#include <algorithm>
#include <utility>
#include <puck_scene.inc>

namespace sim {
namespace {
using namespace puck::abi;
using av::Millis;
template <class T> PkBytes span(const std::vector<T>& items) {
    return bytes(items.data(), items.size() * sizeof(T));
}
void targets(std::vector<PkSwitch>& out, const switch_plan::Targets& list) {
    out.clear();
    out.reserve(list.size());
    for (const auto& item : list) {
        if (item.slot >= 256 || item.group > UINT16_MAX)
            throw std::invalid_argument("Invalid switch slot");
        out.push_back({uint32_t(item.slot), item.on ? PK_POWER_ON : PK_POWER_OFF, item.required,
                       item.receiverOnMs, uint32_t(item.group)});
    }
}
template <class T> PkSeen stamp(const av::Reading<T>& reading, av::Power power = av::Power::unknown) {
    return {reading.started().value_or(0), reading.since(), reading.started().has_value(), uint32_t(power)};
}
void observations(PkScene& fields, const av::State& seen, Millis now, const std::string& route,
                  const av::TvSource& tv, const std::string& codec) {
    fields.power = stamp(seen.receiver, seen.receiver.at(now));
    fields.television = stamp(seen.tv, seen.tv.at(now));
    fields.input_time = stamp(seen.input);
    fields.tv_time = stamp(seen.tvSource);
    fields.codec_time = stamp(seen.codec);
    fields.input = token(route);
    fields.port = token(tv.input);
    fields.actual = token(codec);
}
void diagnostics(PkScene& fields, const SceneTarget& scene, const av::State& seen,
                 const denon::Reading& receiver, Millis now) {
    const auto& rule = scene.codecRule;
    if (rule) {
        fields.expected = token(rule->equals);
        fields.plan.skip = rule->unknown == sim::UnknownCodec::skip;
    }
    if (rule || !scene.audio.empty()) {
        fields.source_current = sim::currentAudioSource(seen, receiver, now);
        try {
            fields.signal_codec = puck::abi::receiver(&receiver).codec;
        } catch (const std::invalid_argument&) {
            // Out-of-grid data cannot authorize audio. Independent power
            // and outlet evidence can still be used.
            fields.source_current = 0;
        }
    }
}
void describe(const sim::ScenePoll& state, uint32_t branch, const std::string& codec) {
    if (branch == PK_BRANCH_NONE || !state.scene.codecRule)
        return;
    auto& target = state.scene;
    const auto& rule = *target.codecRule;
    const auto choice = codecChoice(rule, branch, codec);
    state.branch = "Denon codec " + (choice.observed.empty() ? "unknown" : choice.observed) + " (expected " +
                   rule.equals + ") " + choice.describe(rule);
    state.output.line(state.now, state.branch);
    if (branch == PK_BRANCH_FAIL)
        return;
    if (choice.level)
        sim::insertCompression(target.audio, *choice.level);
    target.codecRule.reset();
}
} // namespace

PkComparison compareGoals(const av::Policy& policy, const SceneTarget& scene, const av::State& seen,
                          const denon::Reading& receiver, Millis now) {
    // All borrowed tokens stay alive for this single synchronous call.
    const auto route = PlayerRoutes::key(seen.input.at(now));
    const auto tv = seen.tvSource.at(now);
    const auto codec = seen.codec.at(now);
    PkScene fields{};
    const auto& target = scene.equipment;
    fields.plan.timeout = policy.timeout;
    fields.plan.attempts = policy.maxAttempts;
    fields.plan.receiver = uint32_t(target.receiver);
    fields.plan.tv = uint32_t(target.tv);
    fields.plan.linked = policy.linkedTv;
    fields.plan.input = token(target.input);
    fields.plan.port = token(target.tvInput);
    observations(fields, seen, now, route, tv, codec);
    diagnostics(fields, scene, seen, receiver, now);
    return std::make_unique<puck::abi::Session>(PK_MODE_DOCUMENTS)->compareScene(now, fields);
}

uint32_t ScenePlanner::decide(uint32_t phase, Millis now, const PkScene& fields, PkDecision& result) {
    if (rehearsal)
        return session.rehearse(phase, now, fields, result);
    return session.exchange(phase, now, fields, result);
}

void ScenePlanner::cancel() {
    if (!run)
        return;
    if (rehearsal) {
        PkDecision result{};
        session.rehearse(PK_EVENT_SCENE_CANCEL, 0, {}, result);
    } else {
        PkBatch fields{};
        fields.kind = PK_EVENT_SCENE_CANCEL;
        PkReply reply{};
        session.tryStep(fields, reply);
    }
    run = 0;
}
ScenePlanner::~ScenePlanner() {
    cancel();
}
void ScenePlanner::reset(const av::Policy& options) {
    cancel();
    current = {};
    targets(guard, options.guard);
    plan = {};
    plan.guard = span(guard);
    plan.timeout = options.timeout;
    plan.attempts = options.maxAttempts;
    plan.lead = options.offLead;
    plan.linked = options.linkedTv;
}

void ScenePlanner::start(const av::Target& target, Millis now, size_t settings) {
    targets(before, target.switches.before);
    targets(after, target.switches.afterRoute);
    input = target.input;
    port = target.tvInput;
    plan.receiver = uint32_t(target.receiver);
    plan.tv = uint32_t(target.tv);
    plan.input = token(input);
    plan.port = token(port);
    plan.before = span(before);
    plan.after = span(after);
    plan.settings = uint32_t(settings);
    names.clear();
    PkScene fields{};
    fields.plan = plan;
    PkDecision result{};
    if (decide(PK_EVENT_SCENE_START, now, fields, result) != PK_STATUS_OK)
        throw std::invalid_argument("Invalid scene plan");
    run = result.run;
    current = {};
}
unsigned ScenePlanner::name(std::string_view text) {
    if (text.empty())
        return 0;
    const auto it = std::find(names.begin(), names.end(), text);
    if (it != names.end())
        return unsigned(it - names.begin()) + 1;
    names.emplace_back(text);
    return unsigned(names.size());
}

av::Decision ScenePlanner::poll(const sim::ScenePoll& state) {
    return advance(state.readings, state.now, {}, state.waiting, &state);
}
av::Decision ScenePlanner::poll(const av::State& seen, Millis now, std::string_view audio,
                                const av::Command& waiting) {
    return advance(seen, now, audio, waiting, nullptr);
}

av::Decision ScenePlanner::advance(const av::State& seen, Millis now, std::string_view audio,
                                   const av::Command& waiting, const sim::ScenePoll* ctx) {
    if (!run)
        return current;
    const auto route = seen.input.at(now);
    const auto tv = seen.tvSource.at(now);
    const auto codec = seen.codec.at(now);
    outlets.reset(seen.switches.size());
    for (const auto& reading : seen.switches)
        outlets.push(stamp(reading, reading.at(now)));
    PkScene fields{};
    fields.run = run;
    fields.plan = plan;
    fields.outlets = outlets.span();
    observations(fields, seen, now, route, tv, codec);
    fields.selected = name(audio);
    fields.waiting = {uint32_t(waiting.device),
                      uint32_t(waiting.power),
                      uint32_t(waiting.slot),
                      (!waiting.required ? PK_ACTION_OPTIONAL : 0u) |
                          (!waiting.input.empty() ? PK_ACTION_INPUT : 0u),
                      uint32_t(waiting.group),
                      name(waiting.setting)};
    std::array<PkSound, 8> options{};
    if (ctx) {
        const auto& scene = ctx->scene;
        const auto& rule = scene.codecRule;
        diagnostics(fields, scene, seen, ctx->receiver, now);
        size_t count = 0;
        const auto add = [&](const denon::Command& command, const std::string& label, unsigned branch) {
            options.at(count++) = sound(command, ctx->receiver, branch, name(label));
        };
        // Supply both conditional alternatives at the same priority without
        // consuming the rule, starting a timer or selecting one speculatively.
        bool added = false;
        const auto alternatives = [&] {
            if (!rule || added)
                return;
            added = true;
            if (rule->thenLevel)
                add(*rule->thenLevel, "Compression", PK_BRANCH_THEN);
            if (rule->elseLevel)
                add(*rule->elseLevel, "Compression", PK_BRANCH_ELSE);
        };
        for (const auto& item : scene.audio) {
            if (std::holds_alternative<denon::SetDynamicEq>(item.value) ||
                std::holds_alternative<denon::DynamicVolume>(item.value))
                alternatives();
            add(item.value, item.label, PK_BRANCH_NONE);
        }
        alternatives();
        fields.choices = bytes(options.data(), count * sizeof(PkSound));
    }
    PkDecision result{};
    if (decide(PK_EVENT_SCENE_POLL, now, fields, result) != PK_STATUS_OK) {
        cancel();
        if (ctx)
            ctx->output.line(now, "Controller rejected invalid scene evidence. No request sent.");
        current = {av::Phase::failed};
        return current;
    }
    if (!result.active)
        run = 0;
    if (ctx)
        describe(*ctx, result.branch, codec);
    auto& item = result.action;
    av::Command cmd{av::Device(item.device), av::Power(item.power)};
    cmd.slot = item.slot;
    cmd.group = item.group;
    cmd.required = !(item.flags & PK_ACTION_OPTIONAL);
    if (waiting.device != av::Device::none && cmd.device == waiting.device)
        cmd = waiting;
    else if (item.flags & PK_ACTION_INPUT)
        cmd.input = input;
    else if (item.setting)
        cmd.setting = item.setting == UINT16_MAX ? "Denon codec" : names.at(item.setting - 1);
    current = {av::Phase(result.phase), std::move(cmd), result.remaining, result.attempt};
    return current;
}
} // namespace sim
