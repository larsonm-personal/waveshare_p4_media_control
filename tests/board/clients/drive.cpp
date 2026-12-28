#include "storage/layout.h"
#include "host.h"
#include "usb/volume.h"
#include "updates/session.h"
#include <wheel_files.h>
#include <remote_id.h>
#include <setup_layout.h>
#include <account_files.h>
#include <entry_file.h>
#include <nlohmann/json.hpp>
#include <ff.h>
#include <cerrno>
#include <cstdio>

namespace ota_trial {
namespace {
using namespace wheel_files;
using namespace maintenance::drive;
constexpr char appPath[] = "/drive/UPDATE.BIN";
constexpr char extra[] = "/drive/SECOND.BIN";

// FatFs extends a writable file up to the available space. Let the actual
// copy report the short write, then free the space for a normal retry.
bool fillDrive(const std::string& path) {
    FIL file{};
    if (f_open(&file, path.c_str(), FA_CREATE_ALWAYS | FA_WRITE) != FR_OK)
        return false;
    const auto result = f_lseek(&file, puck::flash::volume);
    return f_close(&file) == FR_OK && result == FR_OK;
}

bool copyContents(File& requestFile, Volume& drive) {
    for (size_t n = 0; n < requestFile.size;) {
        auto bytes = readHost(n, requestFile.size);
        if (bytes.empty())
            return requestFile.fail("Copy interrupted");
        if (std::fwrite(bytes.data(), 1, bytes.size(), drive.file) != bytes.size())
            return requestFile.fail(errno == ENOSPC ? "Drive full" : "Copy failed");
        n += bytes.size();
        if (!maintenance::job.progress(n, requestFile.size))
            return false;
    }
    const auto result = std::fclose(drive.file);
    drive.file = nullptr;
    if (result)
        return requestFile.fail(errno == ENOSPC ? "Drive full" : "Cannot flush drive");
    return true;
}

bool copyReadOnly(wl_handle_t drive, const char* name) {
    const auto path = fatPath(drive, name);
    FILINFO info{};
    if (f_chmod(path.c_str(), AM_RDO, AM_RDO) != FR_OK || f_stat(path.c_str(), &info) != FR_OK ||
        !(info.fattrib & AM_RDO))
        return false;
    std::printf("OTA host read-only %s\n", name);
    return true;
}

// A PC can remove a template or truncate it despite its original read-only bit.
bool damageTemplates(wl_handle_t drive) {
    const auto missing = fatPath(drive, "display.template.jsonc");
    const auto truncated = fatPath(drive, "pages/setup/menu.template.jsonc");
    FIL file{};
    return f_chmod(missing.c_str(), 0, AM_RDO) == FR_OK && f_unlink(missing.c_str()) == FR_OK &&
           f_chmod(truncated.c_str(), 0, AM_RDO) == FR_OK &&
           f_open(&file, truncated.c_str(), FA_WRITE | FA_CREATE_ALWAYS) == FR_OK &&
           f_close(&file) == FR_OK && f_chmod(truncated.c_str(), AM_RDO, AM_RDO) == FR_OK;
}

// A handset folder may be new. Keep the test host limited to live files.
size_t remoteLimit(std::string_view name) {
    if (!name.starts_with("remotes/"))
        return 0;
    name.remove_prefix(8);
    const auto slash = name.find('/');
    if (slash == name.npos || !image_remote::validId(name.substr(0, slash)))
        return 0;
    const auto file = name.substr(slash + 1);
    if (file == "face.svg")
        return 128 * 1024;
    return file == "profile.jsonc" ? 64 * 1024 : 0;
}

// Mock PC only. One SD transfer holds the edited files, each addressed by
// its live filename. The firmware below reads its own files after eject.
bool copyWheel(File& requestFile, wl_handle_t drive) {
    if (requestFile.size > 6 * maxFile * (std::size(pairs) + setup_layout::factory.size() + 2))
        return requestFile.fail("Files too large");
    device_secret::Entry transfer;
    auto& batch = transfer.text;
    while (batch.size() < requestFile.size) {
        auto bytes = readHost(batch.size(), requestFile.size);
        if (bytes.empty())
            return requestFile.fail("Copy interrupted");
        batch.append(reinterpret_cast<const char*>(bytes.data()), bytes.size());
        if (!maintenance::job.progress(batch.size(), requestFile.size))
            return false;
    }
    auto edits = Json::parse(batch, nullptr, false);
    if (!edits.is_object() || edits.empty())
        return requestFile.fail("No settings files");
    for (const auto& [name, value] : edits.items()) {
        bool allowed = name == ha_enrollment::live || name == ha_enrollment::tokenFile;
        for (const auto& pair : pairs)
            allowed |= name == pair.live;
        for (const auto& page : setup_layout::factory)
            allowed |= name == page.live;
        const auto limit = allowed ? maxFile : remoteLimit(name);
        if (!limit)
            return requestFile.fail("Choose a live file");
        if (!value.is_string() || value.get_ref<const std::string&>().size() > limit)
            return requestFile.fail(allowed ? "File over 8 KiB" : "Handset too large");
    }
    if (requestFile.fault == Fault::damagedTemplates) {
        if (!damageTemplates(drive))
            return requestFile.fail("Cannot damage templates");
        std::printf("OTA host damaged templates\n");
    }
    for (auto& [name, value] : edits.items()) {
        if (remoteLimit(name)) {
            const auto folder = name.substr(0, name.rfind('/'));
            const auto created = f_mkdir(fatPath(drive, folder.c_str()).c_str());
            if (created != FR_OK && created != FR_EXIST)
                return requestFile.fail("Cannot create handset");
        }
        device_secret::Entry content;
        content.text.swap(value.get_ref<std::string&>());
        auto path = std::string(maintenance::drive::root) + "/" + name;
        auto* file = std::fopen(path.c_str(), "wb");
        if (!file)
            return requestFile.fail("Cannot open settings");
        const auto written = std::fwrite(content.text.data(), 1, content.text.size(), file);
        if (std::fclose(file) || written != content.text.size())
            return requestFile.fail("Cannot write settings");
        if (requestFile.fault == Fault::readOnly && !copyReadOnly(drive, name.c_str()))
            return requestFile.fail("Cannot set read-only");
    }
    return true;
}

} // namespace
// Virtual PC. Finish and close the FAT write, then wait for explicit Eject.
bool copyDrive(File& requestFile) {
    maintenance::drive::Volume drive;
    if (!drive.mount(false))
        return requestFile.fail("Drive unavailable");
    if (requestFile.file == DriveFile::settings)
        return copyWheel(requestFile, drive.handle);
    if (requestFile.file == DriveFile::app)
        std::remove(extra); // Only our test binary.
    if (requestFile.fault == Fault::extraFile) {
        auto* second = std::fopen(requestFile.file == DriveFile::wifi ? "/drive/OTHER.JSON" : extra, "wb");
        if (!second || std::fclose(second))
            return requestFile.fail("Cannot create file");
    }
    const auto entry = std::string(root) + "/" + wifiFile;
    drive.file = std::fopen(requestFile.file == DriveFile::wifi ? entry.c_str() : appPath, "wb");
    if (!drive.file)
        return requestFile.fail("Cannot create file");
    if (requestFile.fault == Fault::fullDrive) {
        const auto path = fatPath(drive.handle, "FILLER.TMP");
        if (!fillDrive(path))
            return requestFile.fail("Cannot fill test drive");
        const bool copied = copyContents(requestFile, drive);
        if (f_unlink(path.c_str()) != FR_OK)
            return requestFile.fail("Cannot clear test file");
        return copied;
    }
    if (!copyContents(requestFile, drive))
        return false;
    if (requestFile.fault == Fault::readOnly && requestFile.file == DriveFile::wifi &&
        !copyReadOnly(drive.handle, wifiFile))
        return requestFile.fail("Cannot set read-only");
    return true;
}

} // namespace ota_trial
