#pragma once
#include "remote_store/records.h"
#include <nlohmann/json_fwd.hpp>
#include <wear_levelling.h>

namespace maintenance::drive {
enum class HandsetFiles { keepEdits, restoreStock };
bool publishHandsets(wl_handle_t drive, HandsetFiles mode = HandsetFiles::keepEdits);

// Resolve the factory choices from firmware, even when the drive is damaged.
std::string factoryPack(const nlohmann::json& choices);
const char* compileHandset(const std::string& role, const nlohmann::json& choice, std::string profile,
                           std::string svg, std::string& record);

using Fingerprints = std::array<std::string, remote_store::roles.size()>;
Fingerprints fingerprintHandsets(wl_handle_t drive, const nlohmann::json& choices);
// Build in RAM. Only local approval can publish this pack to flash.
const char* preparePack(wl_handle_t drive, int bank, const nlohmann::json& saved,
                        const nlohmann::json& selected, const Fingerprints& before, const Fingerprints& after,
                        std::string& pack);
} // namespace maintenance::drive
