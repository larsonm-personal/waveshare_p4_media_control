// Exercise the exported archive, including calls no generated owner would make.
#include <puck_session.hpp>
#include <volume_control.h>
#include <nlohmann/json.hpp>
#include <iostream>
#include <limits>
#include <array>
#include <new>

extern "C" uint32_t c_handshake(PkLimits*);
#define REQUIRE(condition)                                                                                   \
    do {                                                                                                     \
        if (!(condition)) {                                                                                  \
            std::cerr << "line " << __LINE__ << ": " #condition "\n";                                        \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

int main() {
    alignas(PK_STATE_ALIGN) uint8_t memory[PK_STATE_BYTES]{};
    // ESP-IDF can give the enclosing dial a base address 4 mod 8.
    using Session = puck::abi::Session;
    static_assert(alignof(Session) == 1);
    alignas(8) std::array<uint8_t, sizeof(Session) + 8> parent{};
    for (int offset = 0; offset < 8; ++offset) {
        auto* embedded = new (parent.data() + offset) Session();
        REQUIRE(!embedded->step(PkBatch{}).effect);
        embedded->~Session();
    }
    {
        Session draft(PK_MODE_DOCUMENTS), device;
        Session demo(PK_MODE_DEMO);
        PkEncoder encoder{};
        PkAdjustment panel{};
        encoder.kind = PK_ENCODER_SELECT;
        encoder.floor = -160;
        encoder.ceiling = -60;
        REQUIRE(draft.exchange(PK_EVENT_ENCODER, 0, encoder, panel) == PK_STATUS_UNAVAILABLE);
        REQUIRE(device.exchange(PK_EVENT_ENCODER, 0, encoder, panel) == PK_STATUS_UNAVAILABLE);
        REQUIRE(demo.exchange(PK_EVENT_ENCODER, 0, encoder, panel) == PK_STATUS_OK);
        PkBatch live{};
        live.kind = PK_EVENT_TURN;
        live.steps = 1;
        PkReply blocked{};
        REQUIRE(demo.tryStep(live, blocked) == PK_STATUS_UNAVAILABLE);
        auto seen = puck::abi::adjust(demo, PK_ENCODER_POLL, 0, 0, puck::abi::DemoSample{-31, false});
        REQUIRE(seen.seen && seen.seen->db == -31 && !seen.pending);
        auto wanted = puck::abi::adjust(demo, PK_ENCODER_TURN, 1, 80);
        REQUIRE(wanted.pending && wanted.target->db == -30 && !wanted.change);
        REQUIRE(!puck::abi::adjust(demo, PK_ENCODER_POLL, 75).change);
        auto sent = puck::abi::adjust(demo, PK_ENCODER_POLL, 76);
        REQUIRE(sent.waiting && sent.change && std::get<denon::SetVolume>(*sent.change).db == -30);
        REQUIRE(!puck::abi::adjust(demo, PK_ENCODER_POLL, 1276).seen);
        Session trial(PK_MODE_TRIAL);
        PkTrial one{};
        one.kind = PK_TRIAL_START;
        one.level = -90;
        PkTrialReport result{};
        REQUIRE(demo.exchange(PK_EVENT_TRIAL, 0, one, result) == PK_STATUS_UNAVAILABLE);
        REQUIRE(device.exchange(PK_EVENT_TRIAL, 0, one, result) == PK_STATUS_UNAVAILABLE);
        REQUIRE(trial.tryStep(live, blocked) == PK_STATUS_UNAVAILABLE);
        REQUIRE(trial.exchange(PK_EVENT_TRIAL, 0, one, result) == PK_STATUS_OK && result.target == -91);
        REQUIRE(trial.exchange(PK_EVENT_TRIAL, 1, one, result) == PK_STATUS_INVALID);
        PkShortcutInput editor{};
        PkShortcutPage page{};
        editor.kind = PK_SHORTCUT_OPEN;
        editor.flags = PK_EDITOR_FLAG_AWAKE | PK_EDITOR_FLAG_LISTEN;
        REQUIRE(draft.exchange(PK_EVENT_SHORTCUT, 0, editor, page) == PK_STATUS_UNAVAILABLE);
        REQUIRE(device.exchange(PK_EVENT_SHORTCUT, 0, editor, page) == PK_STATUS_OK);
        REQUIRE(page.stage == PK_EDITING_LIST);
        const uint16_t chord = 260;
        editor.codes = puck::abi::borrowed(chord);
        PkShortcutInput findKey{editor.codes, PK_SHORTCUT_FIND, PK_EDITOR_FLAG_AWAKE, 0, chord};
        REQUIRE(device.exchange(PK_EVENT_SHORTCUT, 0, findKey, page) == PK_STATUS_OK && page.source == 0);
        findKey.value |= 512;
        REQUIRE(demo.exchange(PK_EVENT_SHORTCUT, 0, findKey, page) == PK_STATUS_OK &&
                page.source == UINT32_MAX);
        findKey.value = chord;
        findKey.flags = 0;
        REQUIRE(device.exchange(PK_EVENT_SHORTCUT, 0, findKey, page) == PK_STATUS_OK &&
                page.source == UINT32_MAX);
        PkHomeKey access{};
        static_assert(sizeof(access) == 28);
        uint32_t choice = 121;
        access.assigned = 16;
        REQUIRE(device.exchange(PK_EVENT_HOME_KEY, 0, access, choice) == PK_STATUS_INVALID && choice == 121);
        access.assigned = 0;
        access.key = 400;
        REQUIRE(demo.exchange(PK_EVENT_HOME_KEY, 0, access, choice) == PK_STATUS_INVALID && choice == 121);
        access.key = 0;
        REQUIRE(draft.exchange(PK_EVENT_HOME_KEY, 0, access, choice) == PK_STATUS_UNAVAILABLE);
        REQUIRE(device.exchange(PK_EVENT_HOME_KEY, 0, access, choice) == PK_STATUS_OK && !choice);
        editor.rows = 2;
        editor.kind = PK_SHORTCUT_SELECT;
        editor.value = 2;
        REQUIRE(device.exchange(PK_EVENT_SHORTCUT, 1, editor, page) == PK_STATUS_INVALID);
        editor.value = 1;
        --editor.codes.bytes;
        REQUIRE(device.exchange(PK_EVENT_SHORTCUT, 1, editor, page) == PK_STATUS_INVALID);
        ++editor.codes.bytes;
        REQUIRE(device.exchange(PK_EVENT_SHORTCUT, 1, editor, page) == PK_STATUS_OK);
        REQUIRE(page.stage == PK_EDITING_EDIT && page.source == 0 && page.chord == chord);
        PkScene query{};
        query.plan.timeout = 100;
        query.plan.attempts = 2;
        query.plan.receiver = PK_POWER_ON;
        PkDecision decision{};
        REQUIRE(draft.exchange(PK_EVENT_SCENE_START, 10, query, decision) == PK_STATUS_UNAVAILABLE);
        REQUIRE(device.rehearse(PK_EVENT_SCENE_START, 10, query, decision) == PK_STATUS_UNAVAILABLE);
        REQUIRE(draft.rehearse(PK_EVENT_REVIEW, 10, query, decision) == PK_STATUS_INVALID);
        PkDocument row{};
        row.version = PK_FORMAT_DOCUMENTS;
        row.operation = PK_DOCUMENT_PLAN;
        row.flags = PK_EVENT_SCENE_START;
        row.facts = puck::abi::borrowed(query);
        PkDocumentReport report{};
        REQUIRE(draft.exchange(PK_EVENT_DOCUMENT, 10, row, report) == PK_STATUS_CAPACITY);
        row.output = puck::abi::writable(decision);
        row.base = 1;
        REQUIRE(draft.exchange(PK_EVENT_DOCUMENT, 10, row, report) == PK_STATUS_OK);
        REQUIRE(report.diagnostic == PK_DIAGNOSTIC_STALE && !decision.run);
        row.expected = row.base;
        query.input = puck::abi::borrowed(decision);
        REQUIRE(draft.exchange(PK_EVENT_DOCUMENT, 10, row, report) == PK_STATUS_INVALID);
        query.input = {};
        REQUIRE(draft.rehearse(PK_EVENT_SCENE_START, 10, query, decision) == PK_STATUS_OK);
        REQUIRE(decision.active && decision.run == 1);
        // A frozen comparison cannot displace the in-progress rehearsal
        // or advance that session's input clock.
        const auto goal = draft.compareScene(50000, query);
        REQUIRE(goal.guard && !goal.audio_current && goal.branch == PK_BRANCH_NONE);
        query.run = decision.run;
        REQUIRE(draft.rehearse(PK_EVENT_SCENE_POLL, 9, query, decision) == PK_STATUS_INVALID);
        REQUIRE(draft.rehearse(PK_EVENT_SCENE_POLL, 10, query, decision) == PK_STATUS_OK);
        REQUIRE(decision.phase == PK_PHASE_MISSING && decision.attempt == 1);
        REQUIRE(draft.rehearse(PK_EVENT_SCENE_CANCEL, 10, query, decision) == PK_STATUS_OK);
        REQUIRE(draft.rehearse(PK_EVENT_SCENE_POLL, 11, query, decision) == PK_STATUS_INVALID);
        // The dry clock and selection never reach the device session.
        query.run = 0;
        REQUIRE(device.exchange(PK_EVENT_SCENE_START, 0, query, decision) == PK_STATUS_OK);
        REQUIRE(decision.active && decision.run == 1);
    }
    {
        Session owner;
        PkScene query{};
        query.plan.timeout = 100;
        query.plan.attempts = 2;
        query.plan.receiver = PK_POWER_ON;
        PkDecision decision{};
        REQUIRE(owner.exchange(PK_EVENT_SCENE_START, 0, query, decision) == PK_STATUS_OK);
        query.run = decision.run;
        // Reproduce a P4 heap allocation that is aligned to four bytes.
        alignas(8) uint8_t raw[sizeof(PkSeen) + 4]{};
        query.outlets = puck::abi::bytes(raw + 4, sizeof(PkSeen));
        REQUIRE(owner.exchange(PK_EVENT_SCENE_POLL, 1, query, decision) == PK_STATUS_INVALID);
        REQUIRE(decision.active);
        puck::abi::Records<PkSeen> slots;
        slots.reset(1);
        slots.push(PkSeen{});
        query.outlets = slots.span();
        REQUIRE(reinterpret_cast<uintptr_t>(query.outlets.data) % alignof(PkSeen) == 0);
        REQUIRE(owner.exchange(PK_EVENT_SCENE_POLL, 1, query, decision) == PK_STATUS_OK);
        REQUIRE(decision.phase == PK_PHASE_MISSING && decision.attempt == 1);
    }
    {
        Session owner;
        static_assert(sizeof(PkReview) == 32);
        PkTicket t{};
        auto ask = [&](uint64_t now, PkReview request) {
            return owner.exchange(PK_EVENT_REVIEW, now, request, t);
        };
        REQUIRE(ask(10, {0, 0, 0, PK_REVIEW_OPEN, 0}) == PK_STATUS_OK);
        const auto a = t.operation;
        REQUIRE(a && !t.source && t.deadline_ms == 300010);
        REQUIRE(ask(11, {a, 1, 0, PK_REVIEW_BEGIN, PK_SCOPE_LOCAL}) == PK_STATUS_INVALID);
        PkReview start{a, 1, 0, PK_REVIEW_BEGIN, PK_SCOPE_BROWSER};
        uint32_t small{};
        REQUIRE(owner.exchange(PK_EVENT_REVIEW, 12, start, small) == PK_STATUS_CAPACITY);
        REQUIRE(ask(12, start) == PK_STATUS_OK);
        const auto op = t.operation;
        REQUIRE(op && t.source == 1 && t.deadline_ms == 120012);
        REQUIRE(ask(13, start) == PK_STATUS_OK && !t.operation);
        REQUIRE(ask(14, {a, 2, op, PK_REVIEW_FINISH, PK_SCOPE_BROWSER}) == PK_STATUS_OK && !t.operation);
        REQUIRE(ask(15, {a, 1, op, PK_REVIEW_FINISH, PK_SCOPE_BROWSER}) == PK_STATUS_OK && !t.operation);
        REQUIRE(ask(16, start) == PK_STATUS_OK && t.operation);
        const auto old = t.operation;
        REQUIRE(ask(17, {0, 0, 0, PK_REVIEW_OPEN, 0}) == PK_STATUS_OK && t.operation != a);
        const auto b = t.operation;
        REQUIRE(ask(18, start) == PK_STATUS_OK && !t.operation);
        start.owner = b;
        REQUIRE(ask(299900, start) == PK_STATUS_OK && t.deadline_ms == 300017);
        const auto active = t.operation;
        REQUIRE(ask(299900, {a, 1, old, PK_REVIEW_FINISH, PK_SCOPE_BROWSER}) == PK_STATUS_OK && !t.operation);
        REQUIRE(ask(299900, {a, 0, 0, PK_REVIEW_CLOSE, 0}) == PK_STATUS_OK);
        PkReview finish{b, 1, active, PK_REVIEW_FINISH, PK_SCOPE_BROWSER};
        REQUIRE(ask(300016, finish) == PK_STATUS_OK && t.operation == active);
        REQUIRE(ask(300016, finish) == PK_STATUS_OK && !t.operation);
        REQUIRE(ask(300017, start) == PK_STATUS_OK && !t.operation);
        REQUIRE(ask(300018, {0, 2, 0, PK_REVIEW_BEGIN, PK_SCOPE_LOCAL}) == PK_STATUS_OK && t.operation);
        const auto local = t.operation;
        REQUIRE(ask(300018, {b, 0, 0, PK_REVIEW_CLOSE, 0}) == PK_STATUS_OK);
        REQUIRE(ask(300019, {0, 2, local, PK_REVIEW_FINISH, PK_SCOPE_LOCAL}) == PK_STATUS_OK &&
                t.operation == local);
    }
    {
        // A write needs the active assignment, a checked operation and
        // current physical evidence. An HA service reply supplies none of them.
        Session owner;
        static_assert(sizeof(PkService) == 80);
        PkDirectReport next{};
        PkDirect select{};
        select.source = 5;
        select.started = 99;
        select.timeout = 500;
        select.event = PK_BUTTON_SELECT;
        select.goal = PK_GOAL_OUTLET;
        select.target = 3;
        select.on = 1;
        select.sample = PK_SAMPLE_DIFFERENT;
        select.limit = 2;
        select.available = 1;
        REQUIRE(owner.exchange(PK_EVENT_DIRECT, 100, select, next) == PK_STATUS_OK && next.operation);
        PkService work{
            {}, 5, next.operation, 100, 2100, 3, PK_SERVICE_CHECK, PK_BINDING_LIGHT, PK_ORIGIN_DIRECT};
        uint32_t gate{};
        auto permit = [&](uint64_t now) { return owner.exchange(PK_EVENT_SERVICE, now, work, gate); };
        REQUIRE(permit(100) == PK_STATUS_OK && gate == PK_GATE_READ);
        ++work.slot;
        REQUIRE(permit(100) == PK_STATUS_OK && gate == PK_GATE_REFUSE);
        --work.slot;
        select.event = PK_BUTTON_CHECKED;
        select.operation = next.operation;
        select.goal = select.on = select.target = 0;
        select.started = 101;
        REQUIRE(owner.exchange(PK_EVENT_DIRECT, 120, select, next) == PK_STATUS_OK && next.operation);
        REQUIRE(permit(120) == PK_STATUS_OK && gate == PK_GATE_REFUSE);
        work.operation = next.operation;
        work.service = PK_SERVICE_ON;
        REQUIRE(permit(120) == PK_STATUS_OK && gate == PK_GATE_REFUSE);
        work.seen = {5, 101, 120, 3, PK_POWER_OFF};
        REQUIRE(permit(120) == PK_STATUS_OK && gate == PK_GATE_WRITE);
        work.seen.power = PK_POWER_ON;
        REQUIRE(permit(120) == PK_STATUS_OK && gate == PK_GATE_UNCHANGED);
        work.seen.source = 6;
        REQUIRE(permit(120) == PK_STATUS_OK && gate == PK_GATE_REFUSE);
        work.seen.source = 5;
        work.binding = PK_BINDING_ABSENT;
        REQUIRE(permit(120) == PK_STATUS_OK && gate == PK_GATE_REFUSE);
        work.binding = PK_BINDING_LIGHT;
        REQUIRE(permit(2100) == PK_STATUS_OK && gate == PK_GATE_REFUSE);
        work.service = UINT32_MAX;
        REQUIRE(permit(2100) == PK_STATUS_INVALID);
    }
    {
        Session owner;
        PkMonitoring view{};
        static_assert(sizeof(PkMonitor) == 40 && sizeof(view) == 40);
        auto step = [&](uint64_t now, PkMonitor sample) {
            return owner.exchange(PK_EVENT_MONITOR, now, sample, view);
        };
        PkEpoch route{1, 0, 2, 3, 4, 0};
        REQUIRE(step(1, {route, 0, PK_MONITOR_WATCH, 0}) == PK_STATUS_OK && view.watching);
        REQUIRE(step(2, {{}, 0, PK_MONITOR_START, 1}) == PK_STATUS_OK && view.phase == PK_CAPTURE_WAITING);
        REQUIRE(step(3, {{}, 4, PK_MONITOR_RECEIVER, PK_POWER_ON}) == PK_STATUS_INVALID);
        REQUIRE(step(4, {{}, 1, PK_MONITOR_RECEIVER, PK_POWER_ON}) == PK_STATUS_OK && view.samples == 0);
        REQUIRE(step(5, {{}, 4, PK_MONITOR_RECEIVER, PK_POWER_ON}) == PK_STATUS_OK && view.origin == 4);
        REQUIRE(view.samples == 1 && view.phase == PK_CAPTURE_RECORDING && view.watching);
        REQUIRE(step(6, {{}, 6, PK_MONITOR_COMPARISON, 0}) == PK_STATUS_OK && view.changes == 1);
        ++route.shield;
        REQUIRE(step(8, {route, 7, PK_MONITOR_UPDATE, 0}) == PK_STATUS_OK && !view.watching);
        REQUIRE(view.phase == PK_CAPTURE_RECORDING && view.until == 60004);
        REQUIRE(step(60004, {{}, 0, PK_MONITOR_TICK, 0}) == PK_STATUS_OK &&
                view.phase == PK_CAPTURE_FINISHED);
        REQUIRE(step(60005, {{}, 0, PK_MONITOR_DISCARD, 0}) == PK_STATUS_OK && !view.samples &&
                !view.changes);
    }
    {
        // Coalesced HA reads cannot complete the independent receiver write.
        Session combined;
        denon::Zone zone{denon::Power::on, "BD", -40.0, false, "Stereo"};
        auto request = puck::abi::level(&zone, -30, 100, 30, 50, 71);
        request.kind = PK_EVENT_TURN;
        request.steps = -1;
        const auto pending = combined.step(request);
        REQUIRE(pending.ticket.operation && pending.ticket.source == 71);
        std::vector<PkObservation> samples{{5, 100, 190, 0, PK_POWER_OFF}, {5, 145, 235, 2, PK_POWER_ON}};
        std::vector<uint32_t> states;
        REQUIRE(puck::abi::observations(combined, 250, 5, samples, states) == PK_STATUS_OK);
        REQUIRE(states.size() == 2 && states[0] == PK_POWER_OFF && states[1] == PK_POWER_ON);
        REQUIRE(puck::abi::observations(combined, 251, 6, samples, states) == PK_STATUS_INVALID);
        samples[0].source = samples[1].source = 6;
        REQUIRE(puck::abi::observations(combined, 252, 6, samples, states) == PK_STATUS_OK);
        samples[0].source = samples[1].source = 5;
        REQUIRE(puck::abi::observations(combined, 253, 5, samples, states) == PK_STATUS_OK);
        REQUIRE(!states[0] && !states[1]);
        samples[1].received_ms = 260;
        REQUIRE(puck::abi::observations(combined, 254, 5, samples, states) == PK_STATUS_INVALID);
        zone.volumeDb = -40.5;
        request = puck::abi::level(&zone, -30, 255, 200, 250, 71);
        request.kind = PK_EVENT_SENT;
        request.operation = pending.ticket.operation;
        request.receipt_ms = 180;
        REQUIRE(combined.step(request).reason == PK_REASON_CONFIRMED);
        samples[0].source = samples[1].source = 6;
        REQUIRE(puck::abi::observations(combined, 5100, 6, samples, states) == PK_STATUS_OK);
        REQUIRE(!states[0] && states[1] == PK_POWER_ON);
        samples[1].slot = 0;
        REQUIRE(puck::abi::observations(combined, 5100, 6, samples, states) == PK_STATUS_INVALID);
    }
    PkLimits limits{};
    REQUIRE(pk_query(PK_FINGERPRINT ^ 1, &limits) == PK_STATUS_MISMATCH);
    REQUIRE(!limits.bytes);
    REQUIRE(pk_query(PK_FINGERPRINT, nullptr) == PK_STATUS_INVALID);
    REQUIRE(c_handshake(&limits) == PK_STATUS_OK);
    REQUIRE(limits.bytes > 0 && limits.bytes <= sizeof(memory) && limits.alignment == alignof(uint64_t));
    REQUIRE(pk_init(memory, limits.bytes - 1, PK_MODE_DEVICE) == PK_STATUS_INVALID);
    REQUIRE(pk_init(memory + 1, limits.bytes, PK_MODE_DEVICE) == PK_STATUS_INVALID);
    REQUIRE(pk_init(memory, limits.bytes, 99) == PK_STATUS_INVALID);
    REQUIRE(pk_init(memory, limits.bytes, PK_MODE_DEVICE) == PK_STATUS_OK);
    REQUIRE(pk_init(memory, limits.bytes, PK_MODE_DEVICE) == PK_STATUS_INVALID);

    denon::Zone zone{denon::Power::on, "BD", -40.0, false, "Stereo"};
    PkBatch b = puck::abi::level(&zone, -30, 100, 0, 20, UINT64_MAX);
    PkReply out{};
    out.value = 314;
    auto step = [&] { return pk_step(memory, &b, &out); };
    REQUIRE(pk_step(memory, nullptr, &out) == PK_STATUS_INVALID);
    REQUIRE(pk_step(memory, &b, reinterpret_cast<PkReply*>(&b)) == PK_STATUS_INVALID);
    REQUIRE(pk_step(memory, &b, reinterpret_cast<PkReply*>(memory)) == PK_STATUS_INVALID);
    REQUIRE(pk_step(memory + 1, &b, &out) == PK_STATUS_INVALID);
    b.kind = UINT32_MAX;
    REQUIRE(step() == PK_STATUS_INVALID);
    b.kind = PK_EVENT_TURN;
    b.steps = -1;
    b.capacity = UINT32_MAX;
    REQUIRE(step() == PK_STATUS_INVALID);
    b.capacity = 0;
    REQUIRE(step() == PK_STATUS_CAPACITY && out.value == 314);
    b.capacity = 1;
    REQUIRE(step() == PK_STATUS_OK && out.effect == PK_EFFECT_SET_VOLUME && out.value == -81);
    REQUIRE(out.ticket.operation == 1 && out.ticket.deadline_ms == 1300);
    b = puck::abi::level(&zone, -30, 190, 160, 190, UINT64_MAX);
    b.kind = PK_EVENT_SENT;
    b.receipt_ms = 150;
    b.operation = 1;
    b.started_ms = 120;
    REQUIRE(step() == PK_STATUS_INVALID && out.ticket.operation == 1);
    b.started_ms = 160;
    b.capacity = 0;
    REQUIRE(step() == PK_STATUS_CAPACITY);
    b.capacity = 1;
    REQUIRE(step() == PK_STATUS_OK && out.effect == PK_EFFECT_READ && out.attempt == 1);
    REQUIRE(out.ticket.operation == 2 && out.ticket.deadline_ms == 1300);
    REQUIRE(step() == PK_STATUS_OK && !out.effect && !out.reason);
    b = {};
    b.kind = PK_EVENT_TICK;
    b.now_ms = 1300;
    REQUIRE(step() == PK_STATUS_OK && out.effect == PK_EFFECT_REVOKE && out.ticket.operation == 2);
    REQUIRE(out.reason == PK_REASON_EXPIRED);
    REQUIRE(step() == PK_STATUS_OK && !out.effect && !out.reason);
    b = puck::abi::level(&zone, -30, 1400, 1300, 1390, 7);
    b.kind = PK_EVENT_TOGGLE;
    REQUIRE(step() == PK_STATUS_OK && out.effect == PK_EFFECT_SET_MUTE && out.value == 1);
    REQUIRE(out.ticket.operation == 3);
    b = {};
    b.kind = PK_EVENT_RESET;
    b.now_ms = 1401;
    REQUIRE(step() == PK_STATUS_OK && out.effect == PK_EFFECT_REVOKE && out.ticket.operation == 3);
    REQUIRE(pk_drop(memory) == PK_STATUS_OK);
    REQUIRE(pk_drop(memory) == PK_STATUS_CLOSED && step() == PK_STATUS_CLOSED);
    REQUIRE(pk_init(memory, limits.bytes, PK_MODE_DEVICE) == PK_STATUS_OK);
    REQUIRE(pk_drop(memory) == PK_STATUS_OK);

    int32_t half = 0;
    REQUIRE(!puck::abi::halfDb(-40.25, half));
    REQUIRE(!puck::abi::halfDb(std::numeric_limits<double>::quiet_NaN(), half));
    REQUIRE(!puck::abi::halfDb(std::numeric_limits<double>::infinity(), half));
    REQUIRE(!puck::abi::command(PK_EFFECT_SET_VOLUME, 37));
    REQUIRE(!puck::abi::command(PK_EFFECT_SET_MUTE, 2));
    REQUIRE(!puck::abi::command(PK_EFFECT_READ, 1));

    // The completion and the latest coalesced poll disagree. Confirm only
    // against the copied post-operation evidence. Ignore a previous receipt.
    using Json = nlohmann::json;
    puck::abi::Session session;
    live_room::VolumeControl control(session);
    const denon::Reading shown{zone, {}};
    Json write{{"action", {{"device", "denon"}, {"key", "turn"}, {"steps", -1}}}};
    control.supply(0, 20, nullptr);
    control.handle({}, write, &shown, -30, 100, {});
    const auto id = control.ticket().operation;
    REQUIRE(id && write.at("action").at("db") == -40.5);
    auto result = Json::object();
    const Json sent{{"level_result", "sent"}};
    zone.volumeDb = -40.5;
    live_room::LevelEvidence proof{
        id + 1, 150, 160, 190, puck::abi::readLevel(&zone), control.ticket().source};
    control.supply(200, 205, &proof);
    control.handle(sent, result, &shown, -30, 210, {});
    REQUIRE(control.ticket().operation == id && result.empty());
    proof.operation = id;
    control.supply(200, 205, &proof);
    control.handle(sent, result, &shown, -30, 211, {});
    REQUIRE(!control.ticket().operation && result.empty());
    // An identical numeric value after a source transition must not confirm.
    Json again{{"action", {{"device", "denon"}, {"key", "turn"}, {"steps", -1}}}};
    control.supply(280, 290, nullptr, 10);
    control.handle({}, again, &shown, -30, 300, {});
    REQUIRE(control.ticket().source == 10);
    proof = {control.ticket().operation, 330, 340, 350, puck::abi::readLevel(&zone), 12};
    REQUIRE(proof.sample.flags & PK_FLAG_LEVEL);
    control.supply(340, 350, &proof, 12);
    control.handle(sent, result, &shown, -30, 360, {});
    REQUIRE(!control.ticket().operation && result.value("stop_turns", false) && !result.contains("action"));
    std::cout << "Session " << limits.bytes << " bytes, batch " << sizeof(b) << ", reply " << sizeof(out)
              << '\n';
    return 0;
}
