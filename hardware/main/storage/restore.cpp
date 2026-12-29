#include "wheel_store.h"
#include "wheel_record.h"
#include "display_nvs.h"
#include "usb/handsets.h"
#include "usb/volume.h"
#include <esp_system.h>
#include <scene_config.h>
#include <cstdio>

namespace trial {
namespace {
constexpr char request[] = "restore_bank2";

bool restoreFiles() {
    using namespace maintenance::drive;
    Volume volume;
    return volume.mount(true) && publishHandsets(volume.handle, HandsetFiles::restoreStock);
}
} // namespace

bool WheelStore::clear() {
    try {
        if (!protectRecovered())
            return false;
    } catch (const std::exception&) {
        return false;
    }
    // The touch task has a small stack. Leave the old wheel intact and
    // run the confirmed reset on the startup task, before USB is shared.
    auto storage = nvs::open_nvs_handle(wheel_record::space, NVS_READWRITE);
    if (!storage || storage->set_item(request, uint8_t(nextBank())) != ESP_OK || storage->commit() != ESP_OK)
        return false;
    std::puts("OTA defaults requested");
    esp_restart();
}

bool WheelStore::resumeReset() {
    esp_err_t error;
    auto storage = nvs::open_nvs_handle(wheel_record::space, NVS_READONLY, &error);
    if (!storage)
        return error == ESP_ERR_NVS_NOT_FOUND;
    uint8_t target{};
    error = storage->get_item(request, target);
    if (error != ESP_OK)
        return error == ESP_ERR_NVS_NOT_FOUND;

    bool restored = false;
    try {
        restored = restoreDefaults(target);
    } catch (const std::exception& e) {
        std::printf("Cannot restore defaults: %s\n", e.what());
    }
    // An interrupted boot resumes the operation. A reported failure (for
    // example a conflicting folder) needs a fresh confirmation after repair.
    storage = nvs::open_nvs_handle(wheel_record::space, NVS_READWRITE);
    if (!storage || storage->erase_item(request) != ESP_OK || storage->commit() != ESP_OK)
        return false;
    std::puts(restored ? "OTA defaults restored" : "OTA defaults incomplete");
    return restored;
}
// Only the separate local restore action can supply these stock bytes.
// Never let an editor turn a failed review into a factory repair.
bool WheelStore::resetStock() {
    const auto& defaults = sim::factorySettings();
    const auto pack = maintenance::drive::factoryPack(defaults.value("remotes", nlohmann::json::object()));
    return !pack.empty() && persist(defaults.dump(), pack) && forgetPrevious() && DisplayNvs{}.clear();
}

bool WheelStore::restoreDefaults(int target) {
    // A broken settings record must not prevent a confirmed reset.
    if (healthy && !active.empty())
        bank = wheel_record::bank(nlohmann::json::parse(active, nullptr, false));

    // A match means power failed after the wheel commit. Only the editable
    // copies still need repair. Never overwrite the newly active bank.
    if (bank != target) {
        if (target != nextBank())
            return false;
        if (!resetStock())
            return false;
        active.clear();
        healthy = wheel_record::readRecord(active);
        if (!healthy || active.empty() || wheel_record::bank(nlohmann::json::parse(active)) != target)
            return false;
    }
    std::puts("OTA wheel cleared");
    return forgetPrevious() && DisplayNvs{}.clear() && restoreFiles();
}
} // namespace trial
