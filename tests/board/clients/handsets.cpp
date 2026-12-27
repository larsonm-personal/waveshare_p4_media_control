// Virtual PC. Read the shared volume through FatFs, independently of the publisher.
#include "console.h"
#include "usb/volume.h"
#include <ff.h>
#include <zlib.h>
#include <cstdio>
#include <string>

namespace ota_trial {
namespace {
using namespace maintenance;
using namespace maintenance::drive;

bool inventory(const std::string& folder) {
    FF_DIR entries{};
    if (f_opendir(&entries, folder.c_str()) != FR_OK)
        return false;
    FILINFO info{};
    bool ok = true;
    for (;;) {
        if (f_readdir(&entries, &info) != FR_OK) {
            ok = false;
            break;
        }
        if (!*info.fname)
            break;
        if (!(info.fattrib & AM_DIR))
            continue;
        for (const auto* name :
             {"profile.jsonc", "face.svg", "profile.template.jsonc", "face.template.svg"}) {
            const auto path = folder + "/" + info.fname + "/" + name;
            FILINFO meta{};
            if (f_stat(path.c_str(), &meta) != FR_OK)
                continue;
            FIL file{};
            if (f_open(&file, path.c_str(), FA_READ) != FR_OK) {
                ok = false;
                break;
            }
            unsigned char block[1024];
            UINT n = 0;
            uLong hash = 0;
            while (f_read(&file, block, sizeof(block), &n) == FR_OK && n)
                hash = crc32(hash, block, n);
            ok = f_close(&file) == FR_OK && ok;
            std::printf("OTA host %s/%s %s %lu %lu\n", info.fname, name, meta.fattrib & AM_RDO ? "ro" : "rw",
                        static_cast<unsigned long>(meta.fsize), hash);
        }
    }
    return f_closedir(&entries) == FR_OK && ok;
}

bool replace(const std::string& path, const char* value) {
    FIL file{};
    if (f_open(&file, path.c_str(), FA_WRITE | FA_CREATE_ALWAYS) != FR_OK)
        return false;
    UINT n{};
    const auto length = std::char_traits<char>::length(value);
    const auto result = f_write(&file, value, length, &n);
    return f_close(&file) == FR_OK && result == FR_OK && n == length;
}
} // namespace

Screen inspectHandsets() {
    Volume volume;
    if (!volume.mount() || !inventory(fatPath(volume.handle, "remotes")))
        return Screen::failed;
    std::printf("OTA host listed handsets\n");
    return Screen::armed;
}

Screen editHandsets() {
    Volume volume;
    if (!volume.mount())
        return Screen::failed;
    const auto rootPath = fatPath(volume.handle, "remotes/");
    const auto folder = rootPath + "shield-2019/";
    const auto map = folder + "profile.template.jsonc";
    const auto image = folder + "face.template.svg";
    // The host can bypass read-only, edit a complete pair, leave another
    // incomplete, and add a private folder just before power is lost.
    if (f_chmod(map.c_str(), 0, AM_RDO) != FR_OK || f_unlink(map.c_str()) != FR_OK ||
        f_chmod(image.c_str(), 0, AM_RDO) != FR_OK || !replace(image, "truncated") ||
        !replace(folder + "profile.jsonc", "edited map") || !replace(folder + "face.svg", "edited drawing") ||
        f_chmod((folder + "face.svg").c_str(), AM_RDO, AM_RDO) != FR_OK ||
        f_unlink((rootPath + "denon-rc1262/face.svg").c_str()) != FR_OK ||
        f_mkdir((rootPath + "private").c_str()) != FR_OK ||
        !replace(rootPath + "private/profile.jsonc", "private map") ||
        !replace(rootPath + "private/face.svg", "private drawing"))
        return Screen::failed;
    std::printf("OTA host edited handsets\n");
    return Screen::armed;
}
} // namespace ota_trial
