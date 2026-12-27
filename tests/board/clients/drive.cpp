#include "host.h"
#include "usb/volume.h"
#include "updates/session.h"
#include <wheel_files.h>
#include <setup_layout.h>
#include <account_files.h>
#include <entry_file.h>
#include <nlohmann/json.hpp>
#include <cstdio>

namespace ota_trial {
namespace {
using namespace wheel_files;
using maintenance::drive::entry;
constexpr char appPath[] = "/drive/UPDATE.BIN";
constexpr char extra[] = "/drive/SECOND.BIN";
// Mock PC only. One SD transfer holds the edited files, each addressed by
// its live filename. The firmware below reads its own files after eject.
bool copyWheel(File& requestFile) {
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
        if (!allowed)
            return requestFile.fail("Choose a live file");
        if (!value.is_string() || value.get_ref<const std::string&>().size() > maxFile)
            return requestFile.fail("File over 8 KiB");
    }
    for (auto& [name, value] : edits.items()) {
        device_secret::Entry content;
        content.text.swap(value.get_ref<std::string&>());
        auto path = std::string(maintenance::drive::root) + "/" + name;
        auto* file = std::fopen(path.c_str(), "wb");
        if (!file)
            return requestFile.fail("Cannot open settings");
        const auto written = std::fwrite(content.text.data(), 1, content.text.size(), file);
        if (std::fclose(file) || written != content.text.size())
            return requestFile.fail("Cannot write settings");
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
        return copyWheel(requestFile);
    if (requestFile.file == DriveFile::app)
        std::remove(extra); // Only our test binary.
    if (requestFile.fault == Fault::extraFile) {
        auto* second = std::fopen(requestFile.file == DriveFile::wifi ? "/drive/OTHER.JSON" : extra, "wb");
        if (!second || std::fclose(second))
            return requestFile.fail("Cannot create file");
    }
    drive.file = std::fopen(requestFile.file == DriveFile::wifi ? entry : appPath, "wb");
    if (!drive.file)
        return requestFile.fail("Cannot create file");
    for (size_t n = 0; n < requestFile.size;) {
        auto bytes = readHost(n, requestFile.size);
        if (bytes.empty())
            return requestFile.fail("Copy interrupted");
        if (std::fwrite(bytes.data(), 1, bytes.size(), drive.file) != bytes.size())
            return requestFile.fail("Copy failed");
        n += bytes.size();
        if (!maintenance::job.progress(n, requestFile.size))
            return false;
    }
    const auto result = std::fclose(drive.file);
    drive.file = nullptr;
    return result == 0 || requestFile.fail("Cannot flush drive");
}

} // namespace ota_trial
