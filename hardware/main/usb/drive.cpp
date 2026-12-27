#include "drive.h"
#include "files.h"
#include "volume.h"
#include "wheel_drive.h"
#include "settings/setup.h"
#include <entry.h>
#include <account_files.h>
#include <cstdio>
#include <cstring>
#include <string>
#include <dirent.h>
#include <sys/stat.h>

namespace maintenance::drive {
namespace {
const auto wifiPath = std::string(root) + "/" + wifiFile;
const auto tokenPath = std::string(root) + "/" + ha_enrollment::tokenFile;

// Before sharing, discard both edits. Only a clean eject supplies a token
// buffer and stages the Wi-Fi settings. Reset both even if one is invalid.
bool resetEntries(wl_handle_t drive, device_secret::Entry* token = nullptr) {
    const auto* haError = makeWritable(drive, ha_enrollment::tokenFile)
                              ? ha_enrollment::resetToken(tokenPath.c_str(), token)
                              : "Cannot restore HA entry";
    if (!makeWritable(drive, wifiFile))
        return job.fail("Cannot restore Wi-Fi entry");
    if (token) {
        if (!setup::readEntry(job, wifiPath.c_str()))
            return false;
    } else if (const auto* error = wifi_settings::resetEntry(wifiPath.c_str())) {
        return job.fail(error);
    }
    return !haError || job.fail(haError);
}

// Device side. Use only the mounted filesystem to decide what to review.
static bool readApp(firmware::Review& update, Progress& status, Volume& drive, bool preview) {
    DIR* entries = opendir(root);
    if (!entries)
        return status.fail("Cannot list drive");
    int files = 0;
    std::string name;
    while (auto* item = readdir(entries)) {
        const char* ext = strrchr(item->d_name, '.');
        if (item->d_name[0] != '.' && item->d_type == DT_REG && ext && !strcasecmp(ext, ".bin")) {
            ++files;
            name = std::string(root) + "/" + item->d_name;
        }
    }
    closedir(entries);
    if (!files && preview)
        return true;
    if (files != 1)
        return status.fail("Need one .bin file");
    struct stat info{};
    if (stat(name.c_str(), &info) || info.st_size <= 0)
        return status.fail("Incomplete file");
    // After eject the directory is authoritative. No PC length is available.
    const auto length = size_t(info.st_size);
    if (!preview && length != update.file.length)
        return status.fail("File changed");
    drive.file = std::fopen(name.c_str(), "rb");
    if (!drive.file)
        return status.fail("Cannot open file");
    if (!firmware::begin(length, preview))
        return false;
    static uint8_t data[4096];
    while (size_t n = std::fread(data, 1, sizeof(data), drive.file)) {
        if (!firmware::write({data, n}) || !status.progress(firmware::received(), length))
            return false;
    }
    firmware::Offer staged;
    return !std::ferror(drive.file) ? firmware::complete(preview ? update.file : staged)
                                    : status.fail("Cannot read file");
}

} // namespace
// Before handing the volume to the PC, replace a missing template or
// discard an interrupted edit. Never import a file on startup or connect.
bool prepare() {
    Volume drive;
    if (!drive.mount(true))
        return job.fail("Drive unavailable");
    if (!resetEntries(drive.handle) || !publishWheel(job, drive.handle))
        return false;
    std::printf("OTA drive wifi_password_entry.json ready\n");
    return true;
}

Screen eject() {
    Volume drive;
    if (!drive.mount()) {
        job.fail("Drive not ready");
        return Screen::failed;
    }
    device_secret::Entry token;
    Edit edit = Edit::none;
    if (!resetEntries(drive.handle, &token) || !reviewWheel(job, drive.handle, edit, token))
        return Screen::failed;
    switch (edit) {
    case Edit::wifi:
        return Screen::wifiReview;
    case Edit::settings:
        return Screen::wheelReview;
    case Edit::unchanged:
        return Screen::menu;
    case Edit::none:
        break;
    }
    if (!readApp(image, job, drive, true))
        return Screen::failed;
    return image.file.length ? Screen::review : Screen::menu;
}

bool stage(firmware::Review& update, Progress& status) {
    Volume drive;
    if (!drive.mount())
        return status.fail("Drive not ready");
    return readApp(update, status, drive, false);
}
} // namespace maintenance::drive
