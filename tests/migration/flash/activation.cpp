// Real wheel store, Rust document service and generated adapters.
// Only the SDK, flash device and private account provider are doubles.
#include "nvs_handle.hpp"
#include <storage/wheel_store.h>
#include <storage/wheel_record.h>
#include <storage/display_nvs.h>
#include <remote_store/records.h>
#include <enrollment.h>
#include <scene_config.h>
#include <iostream>
#include <stdexcept>
#include <utility>

esp_err_t nvs::Handle::commit() {
    const bool primary = name == wheel_record::key;
    if ((primary && fault == Fault::activate) || (!primary && fault == Fault::backup))
        return -1;
    if (erase)
        stored.erase(name);
    else
        stored[name] = bytes;
    ++writes;
    if (primary && fault == Fault::readback)
        rejectRead = true;
    return ESP_OK;
}
namespace ha_enrollment {
std::optional<SwitchAccount> switchAccount([[maybe_unused]] const Roles& roles) {
    return {};
}
} // namespace ha_enrollment
namespace trial {
bool DisplayNvs::load([[maybe_unused]] puck::Settings& settings) {
    return false;
}
bool DisplayNvs::save([[maybe_unused]] const puck::Settings& settings) {
    return true;
}
bool DisplayNvs::clear() {
    return true;
}
bool WheelStore::clear() {
    return false;
}
// The SDK-backed implementation calls restoreDefaults on this wheel.
// cppcheck-suppress functionStatic
bool WheelStore::resumeReset() {
    return true;
}
} // namespace trial
namespace remote_store {
std::array<std::string, 2> banks;
size_t stages{};
std::string installed(int bank) {
    return banks.at(bank);
}
bool writeVerified(int bank, const std::string& bytes) {
    ++stages;
    if (nvs::fault == nvs::Fault::stage) {
        banks.at(bank) = bytes.substr(0, 8);
        return false;
    }
    banks.at(bank) = bytes;
    if (nvs::fault == nvs::Fault::replaceSource)
        nvs::stored[wheel_record::key] += " ";
    return true;
}
std::string inflateRecord([[maybe_unused]] std::string_view packed) {
    throw std::logic_error("Unexpected payload");
}
uint32_t word(std::string_view bytes, size_t at) {
    uint32_t value;
    std::memcpy(&value, bytes.substr(at, sizeof(value)).data(), sizeof(value));
    return value;
}
} // namespace remote_store

namespace {
using nvs::Fault;
using nvs::stored;
using remote_store::banks;
using trial::WheelStore;
#define CHECK(condition)                                                                                     \
    do {                                                                                                     \
        if (!(condition))                                                                                    \
            throw std::runtime_error("Line " + std::to_string(__LINE__) + " " #condition);                   \
    } while (false)
struct Snapshot {
    decltype(stored) nvsCopy = stored;
    decltype(banks) packs = banks;
    void load() const {
        stored = nvsCopy;
        banks = packs;
        nvs::writes = 0;
        remote_store::stages = 0;
        nvs::fault = Fault::none;
        nvs::rejectRead = false;
    }
};

void check() {
    std::string pack(24, '\0');
    pack[0] = 20;
    pack.replace(4, 4, "RMT2");
    auto old = sim::factorySettings();
    old["remotes"] = nlohmann::json::object();
    old["volume_ceiling_db"] = -35;
    auto changed = old;
    changed["volume_ceiling_db"] = -40;
    const auto next = changed.dump();
    stored["private-marker"] = "unchanged";
    WheelStore first;
    first.boot();
    auto initial = first.reviewKey(old.dump(), pack);
    CHECK(!initial.empty() && first.commit(old.dump(), pack, initial));
    first.boot();
    CHECK(first.valid() && first.handsetBank() == 1 && first.document() == old);
    const Snapshot prior;
    const auto base = stored.at(wheel_record::key);
    // An inaccessible selector must never be mistaken for an empty device.
    std::string probe = base;
    nvs::initResult = -1;
    CHECK(!wheel_record::readRecord(probe) && probe.empty());
    nvs::initResult = ESP_OK;
    nvs::fault = Fault::open;
    CHECK(!wheel_record::readRecord(probe) && stored == prior.nvsCopy);
    prior.load();
    CHECK(wheel_record::readRecord(probe) && probe == base);
    auto local = old.at("display");
    local["dark_after_seconds"] = 120;
    const auto display = wheel_files::Edit::display(old, local);
    auto timed = old;
    timed.at("display")["dark_after_seconds"] = 120;
    CHECK(!display.reload() && display.value() == timed);
    CHECK(display.files().size() == 1 &&
          display.files().at("display.jsonc") == wheel_files::render(timed)[0]);
    CHECK(first.saveEdit(display) && first.document() == timed);
    CHECK(!remote_store::stages && banks == prior.packs);
    prior.load();
    first.boot();
    const wheel_files::Edit limit(old, changed);
    CHECK(!limit.reload() && limit.files().size() == 1 && limit.files().contains("room.jsonc"));
    const auto canonical = wheel_files::read(wheel_files::render(changed));
    CHECK(limit.value() == changed && limit.value().dump() == canonical.dump());
    CHECK(limit.files().at("room.jsonc") == wheel_files::render(canonical)[2]);
    for (auto failure : {Fault::activate, Fault::readback, Fault::none}) {
        prior.load();
        WheelStore live;
        live.boot();
        nvs::fault = failure;
        CHECK(live.saveEdit(limit) == (failure == Fault::none));
        nvs::fault = Fault::none;
        CHECK(live.document() == (failure == Fault::none ? changed : old));
        CHECK(!remote_store::stages && banks == prior.packs);
        if (failure == Fault::none)
            CHECK(!live.saveEdit(limit));
        WheelStore boot;
        boot.boot();
        CHECK(boot.document() == (failure == Fault::activate ? old : changed));
    }
    prior.load();
    auto other = old;
    other["scene_worker"]["timeout_ms"] = 1234;
    const wheel_files::Edit topology(old, other);
    CHECK(topology.reload() && !first.saveEdit(topology) && !nvs::writes);

    auto invalid = changed;
    invalid["version"] = 3;
    CHECK(first.reviewKey(invalid.dump(), pack).empty());
    invalid = changed;
    invalid[wheel_record::selector] = 0;
    CHECK(first.reviewKey(invalid.dump(), pack).empty());

    for (auto failure :
         {Fault::backup, Fault::stage, Fault::activate, Fault::replaceSource, Fault::readback, Fault::none}) {
        prior.load();
        WheelStore live;
        live.boot();
        const auto review = live.reviewKey(next, pack);
        CHECK(!review.empty());
        CHECK(!live.commit(next, pack, {}));
        CHECK(!live.commit(next + " ", pack, review));
        CHECK(!live.commit(next, pack + "x", review));
        auto stale = review;
        ++stale.generation;
        CHECK(!live.commit(next, pack, stale));
        banks[1].back() ^= 1;
        CHECK(!live.commit(next, pack, review));
        banks[1] = pack;
        CHECK(!nvs::writes && !remote_store::stages);
        nvs::fault = failure;
        const bool accepted = live.commit(next, pack, review);
        CHECK(accepted == (failure == Fault::none));
        if (failure == Fault::backup)
            CHECK(!remote_store::stages);
        if (accepted)
            CHECK(!live.commit(next, pack, review));
        nvs::fault = Fault::none;
        WheelStore boot;
        boot.boot();
        // If readback failed after the atomic write, the next boot may
        // observe the new complete combination, never an intermediate one.
        const bool published = accepted || failure == Fault::readback;
        CHECK(boot.valid() && boot.document() == (published ? changed : old));
        CHECK(boot.handsetBank() == (published ? 0 : 1));
        CHECK(stored.at("private-marker") == "unchanged");
        if (!published && failure != Fault::replaceSource)
            CHECK(stored.at(wheel_record::key) == base);
    }

    const Snapshot after;
    // A transient read failure is not permission to overwrite a wheel.
    prior.load();
    nvs::rejectRead = true;
    WheelStore unreadable;
    unreadable.boot();
    CHECK(!unreadable.valid());
    CHECK(unreadable.reviewKey(next, {}, WheelStore::Review::usb).empty());
    CHECK(!nvs::writes);
    // A damaged blob can disappear during SDK CRC validation. Require an
    // explicit USB review and invalidate it if either record reappears.
    prior.load();
    nvs::fault = Fault::badChunk;
    WheelStore lost;
    lost.boot();
    CHECK(!lost.valid() && lost.reviewKey(next, {}).empty());
    const auto restore = lost.reviewKey(next, {}, WheelStore::Review::usb);
    CHECK(!restore.empty());
    stored[wheel_record::previous] = base;
    CHECK(!lost.commit(next, {}, restore));
    stored.erase(wheel_record::previous);
    stored[wheel_record::key] = base;
    CHECK(!lost.commit(next, {}, restore));
    stored.erase(wheel_record::key);
    CHECK(!nvs::writes && !lost.commit(next, {}, {}));
    CHECK(lost.commit(next, {}, restore));
    lost.boot();
    CHECK(lost.valid() && lost.document() == changed && stored.at("private-marker") == "unchanged");
    for (auto damaged : {0, 1, 2, 3}) {
        after.load();
        if (damaged == 0)
            stored.at(wheel_record::key) = "{";
        if (damaged == 1)
            stored.at(wheel_record::key) = invalid.dump();
        if (damaged == 2)
            banks[0].clear();
        if (damaged == 3)
            stored.erase(wheel_record::key);
        const Snapshot beforeBoot;
        WheelStore recovered;
        recovered.boot();
        CHECK(recovered.recovered() && recovered.valid() && recovered.document() == old);
        CHECK(stored == beforeBoot.nvsCopy && banks == beforeBoot.packs);
    }
    after.load();
    banks[0] = "damaged";
    WheelStore recovered;
    recovered.boot();
    const auto repair = recovered.reviewKey(next, pack);
    CHECK(!repair.empty());
    // Cut power just after the bytes in the damaged slot are restored.
    // The old selector for those bytes must not become the active record.
    nvs::fault = Fault::stage;
    CHECK(!recovered.commit(next, pack, repair));
    nvs::fault = Fault::none;
    banks[0] = pack;
    WheelStore restarted;
    restarted.boot();
    CHECK(restarted.valid() && restarted.handsetBank() == 1 && restarted.document() == old);
    CHECK(stored.at("private-marker") == "unchanged");
    std::cout << "Approval, staged failure, activation, readback, fallback and interrupted repair passed.\n";
}
} // namespace
int main() try { check(); } catch (const std::exception& e) {
    std::cerr << e.what() << '\n';
    return 1;
}
