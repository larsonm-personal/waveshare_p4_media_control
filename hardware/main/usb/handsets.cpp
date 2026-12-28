#include "storage/layout.h"
#include "handsets.h"
#include "files.h"
#include "volume.h"
#include <ff.h>
#include <nlohmann/json.hpp>
#include <algorithm>
#include <stdexcept>
#include <zlib.h>
#include <string_view>

namespace maintenance::drive {
namespace {
struct FactoryPair {
    const char* id;
    const unsigned char* data;
    size_t packed, profile, drawing;
};
#include "factory_handsets.h"

bool roomForHandset(const std::string& path, const FactoryPair& pair, bool seed) {
    FATFS* fs{};
    DWORD free{};
    if (f_getfree(path.c_str(), &free, &fs) != FR_OK)
        return false;
    // Reserve a complete update even when unrelated PC files occupy the drive.
    constexpr size_t slot = puck::flash::slot;
    const size_t cluster = fs->csize * FF_MAX_SS;
    const auto clusters = [cluster](size_t n) { return (n + cluster - 1) / cluster; };
    if (seed)
        return free >= clusters(slot) + 1 + clusters(pair.profile) + clusters(pair.drawing);

    // Check the whole folder before truncating any one file. Only count
    // growth, since FatFs can reuse each file's existing clusters.
    size_t growth = 0;
    for (const auto* file : {"/profile.jsonc", "/face.svg"}) {
        FILINFO info{};
        const auto status = f_stat((path + file).c_str(), &info);
        if ((status != FR_OK && status != FR_NO_FILE) || (info.fattrib & AM_DIR))
            return false;
        const auto want = clusters(std::string_view(file).ends_with(".svg") ? pair.drawing : pair.profile);
        const auto have = status == FR_OK ? clusters(info.fsize) : 0;
        if (want > have)
            growth += want - have;
    }
    return growth == 0 || free >= clusters(slot) + growth;
}

bool unpack(const FactoryPair& pair, std::string& bytes) {
    uLongf size = pair.profile + pair.drawing;
    bytes.resize(size);
    return uncompress(reinterpret_cast<Bytef*>(bytes.data()), &size, pair.data, pair.packed) == Z_OK &&
           size == bytes.size();
}

bool publish(wl_handle_t drive, const FactoryPair& pair, HandsetFiles mode) {
    const auto name = std::string("remotes/") + pair.id;
    const auto target = fatPath(drive, name.c_str());
    FILINFO info{};
    const auto result = f_stat(target.c_str(), &info);
    const bool seed = result == FR_NO_FILE;
    if (!seed && (result != FR_OK || !(info.fattrib & AM_DIR)))
        return false;

    // Publish one editable pair. Keep the originals in firmware for restore.
    // A dot is not a valid character in a handset ID.
    const auto folder = seed ? fatPath(drive, "remotes/.factory") : target;
    const bool replace = seed || mode == HandsetFiles::restoreStock;
    if (replace && !roomForHandset(target, pair, seed))
        return false;
    if (seed) {
        const auto created = f_mkdir(folder.c_str());
        if (created != FR_OK && created != FR_EXIST)
            return false;
    }

    if (replace) {
        std::string bytes;
        if (!unpack(pair, bytes))
            return false;
        const std::string_view data(bytes);
        return refresh(folder + "/profile.jsonc", data.substr(0, pair.profile), false) &&
               refresh(folder + "/face.svg", data.substr(pair.profile), false) &&
               (!seed || f_rename(folder.c_str(), target.c_str()) == FR_OK);
    }

    // A missing half may belong to an interrupted user edit. Never pair the
    // surviving file with an unrelated factory drawing or map.
    return makeWritable(drive, (name + "/profile.jsonc").c_str()) &&
           makeWritable(drive, (name + "/face.svg").c_str());
}
} // namespace

bool publishHandsets(wl_handle_t drive, HandsetFiles mode, std::string_view only) {
    const auto created = f_mkdir(fatPath(drive, "remotes").c_str());
    if (created != FR_OK && created != FR_EXIST)
        return false;
    bool complete = true;
    bool found = false;
    for (const auto& pair : handsets) {
        if (!only.empty() && only != pair.id)
            continue;
        found = true;
        if (!publish(drive, pair, mode))
            complete = false;
    }
    return found && complete;
}

void factoryHandsets(const PublishPair& publish) {
    for (const auto& pair : handsets) {
        std::string bytes;
        if (!unpack(pair, bytes))
            throw std::runtime_error("Factory handset unavailable");
        publish(pair.id, bytes.substr(0, pair.profile), bytes.substr(pair.profile));
    }
}

std::string factoryPack(const nlohmann::json& choices) {
    remote_store::Records records;
    for (size_t i = 0; i < records.size(); ++i) {
        const std::string role(remote_store::roles[i]);
        if (!choices.contains(role))
            continue;
        const auto& choice = choices.at(role);
        const auto& id = choice.at("profile").get_ref<const std::string&>();
        const auto* pair = std::find_if(std::begin(handsets), std::end(handsets),
                                        [&](const FactoryPair& p) { return p.id == id; });
        std::string bytes;
        if (pair == std::end(handsets) || !unpack(*pair, bytes))
            throw std::runtime_error("Factory handset unavailable");
        if (const auto* error = compileHandset(role, choice, bytes.substr(0, pair->profile),
                                               bytes.substr(pair->profile), records[i]))
            throw std::runtime_error(error);
    }
    return remote_store::pack(records);
}
} // namespace maintenance::drive
